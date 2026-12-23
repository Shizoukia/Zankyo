use libpulse_binding::{
    context::{Context, FlagSet, State},
    mainloop::standard::Mainloop,
    operation::{Operation, State as OperationState},
    proplist::Proplist,
    time::MicroSeconds,
};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

pub const APP: &str = "dev.shizoukia.zankyo";
pub type Result<T> = std::result::Result<T, String>;

pub struct Pulse {
    pub ctx: Context,
    main: Mainloop,
}

impl Pulse {
    pub fn open() -> Result<Self> {
        let main = Mainloop::new().ok_or("PulseAudio mainloop")?;
        let mut props = Proplist::new().ok_or("PulseAudio properties")?;
        props
            .set_str("application.id", APP)
            .map_err(|_| "application.id")?;
        let mut ctx =
            Context::new_with_proplist(&main, "Zankyo", &props).ok_or("PulseAudio context")?;
        ctx.connect(None, FlagSet::NOAUTOSPAWN, None)
            .map_err(|e| format!("PulseAudio: {e}"))?;
        let mut pulse = Self { ctx, main };
        pulse.until(|p| p.ctx.get_state() == State::Ready)?;
        Ok(pulse)
    }

    pub fn tick(&mut self) -> Result<()> {
        self.main
            .prepare(Some(MicroSeconds(20000)))
            .map_err(|e| format!("{e}"))?;
        self.main.poll().map_err(|e| format!("{e}"))?;
        self.main.dispatch().map_err(|e| format!("{e}"))?;
        if !self.ctx.get_state().is_good() {
            return Err(format!("PulseAudio: {}", self.ctx.errno()));
        }
        Ok(())
    }

    pub fn until(&mut self, done: impl Fn(&Self) -> bool) -> Result<()> {
        let end = Instant::now() + Duration::from_secs(2);
        while !done(self) {
            if Instant::now() >= end {
                return Err("PulseAudio timeout".into());
            }
            self.tick()?;
        }
        Ok(())
    }

    pub fn wait<T: ?Sized>(&mut self, op: Operation<T>) -> Result<()> {
        self.until(|_| op.get_state() != OperationState::Running)?;
        if op.get_state() != OperationState::Done {
            return Err(format!("PulseAudio: {}", self.ctx.errno()));
        }
        Ok(())
    }

    fn change(
        &mut self,
        start: impl FnOnce(&mut Context, Box<dyn FnMut(bool)>) -> Operation<dyn FnMut(bool)>,
    ) -> Result<()> {
        let success = Rc::new(Cell::new(false));
        let result = success.clone();
        let op = start(&mut self.ctx, Box::new(move |ok| result.set(ok)));
        self.wait(op)?;
        success
            .get()
            .then_some(())
            .ok_or_else(|| format!("PulseAudio: {}", self.ctx.errno()))
    }

    pub fn load(&mut self, module: &str, args: &str) -> Result<u32> {
        let id = Rc::new(Cell::new(u32::MAX));
        let result = id.clone();
        self.wait(
            self.ctx
                .introspect()
                .load_module(module, args, move |i| result.set(i)),
        )?;
        if id.get() == u32::MAX {
            return Err(format!("{module}: {}", self.ctx.errno()));
        }
        Ok(id.get())
    }

    pub fn unload(&mut self, index: u32) -> Result<()> {
        self.change(|ctx, cb| ctx.introspect().unload_module(index, cb))
    }

    pub fn move_stream(&mut self, index: u32, sink: &str) -> Result<()> {
        self.change(|ctx, cb| {
            ctx.introspect()
                .move_sink_input_by_name(index, sink, Some(cb))
        })
    }

    pub fn defaults(&mut self) -> Result<(String, String)> {
        let names = Rc::new(Cell::new(None));
        let result = names.clone();
        self.wait(self.ctx.introspect().get_server_info(move |info| {
            result.set(Some((
                info.default_sink_name.as_deref().unwrap_or_default().into(),
                info.default_source_name
                    .as_deref()
                    .unwrap_or_default()
                    .into(),
            )));
        }))?;
        names.take().ok_or("PulseAudio server unavailable".into())
    }

    pub fn set_sink(&mut self, id: &str) -> Result<()> {
        self.change(|ctx, cb| ctx.set_default_sink(id, cb))
    }
    pub fn set_source(&mut self, id: &str) -> Result<()> {
        self.change(|ctx, cb| ctx.set_default_source(id, cb))
    }
}

pub fn default_output() -> Option<String> {
    Pulse::open()
        .and_then(|mut p| p.defaults())
        .ok()
        .map(|v| v.0)
}

pub fn set_default_output(id: &str) -> Result<()> {
    Pulse::open()?.set_sink(id)
}
