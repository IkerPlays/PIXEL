use crate::{Manifest, Permission};
use pixel_core::{Error, Result};
use wasmi::{Config, Engine, Linker, Module, Store, StoreLimits, StoreLimitsBuilder};

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub memory_bytes: usize,
    /// Roughly the number of instructions one call may execute.
    pub fuel: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            memory_bytes: 512 << 20,
            fuel: 4_000_000_000,
        }
    }
}

/// A loaded module. It imports nothing, so it can only touch the bytes we copy in.
pub struct Plugin {
    pub manifest: Manifest,
    engine: Engine,
    module: Module,
    limits: Limits,
}

fn fail(e: impl std::fmt::Display) -> Error {
    Error::msg(format!("plugin error: {e}"))
}

impl Plugin {
    pub fn load(manifest: Manifest, code: &[u8], limits: Limits) -> Result<Self> {
        let mut config = Config::default();
        config.consume_fuel(true);
        let engine = Engine::new(&config);
        let module = Module::new(&engine, code).map_err(fail)?;
        if module.imports().next().is_some() {
            return Err(fail("imports are not allowed by API 1.0"));
        }
        Ok(Self {
            manifest,
            engine,
            module,
            limits,
        })
    }

    /// Runs `alloc(len) -> ptr` then `apply(ptr, width, height)` on straight-alpha RGBA8 pixels.
    pub fn apply_image(&mut self, pixels: &mut [u8], width: usize, height: usize) -> Result<()> {
        if !self.manifest.permissions.contains(&Permission::Image) {
            return Err(fail(
                "the manifest does not request the \"image\" permission",
            ));
        }
        if pixels.len() != width * height * 4 {
            return Err(fail("invalid image buffer"));
        }
        let limits: StoreLimits = StoreLimitsBuilder::new()
            .memory_size(self.limits.memory_bytes)
            .instances(1)
            .memories(1)
            .build();
        let mut store = Store::new(&self.engine, limits);
        store.limiter(|l| l);
        store.set_fuel(self.limits.fuel).map_err(fail)?;
        let instance = Linker::new(&self.engine)
            .instantiate_and_start(&mut store, &self.module)
            .map_err(fail)?;
        let memory = instance
            .get_memory(&store, "memory")
            .ok_or_else(|| fail("no exported memory"))?;
        let alloc = instance
            .get_typed_func::<u32, u32>(&store, "alloc")
            .map_err(fail)?;
        let apply = instance
            .get_typed_func::<(u32, u32, u32), ()>(&store, "apply")
            .map_err(fail)?;
        let len = u32::try_from(pixels.len()).map_err(fail)?;
        let ptr = alloc.call(&mut store, len).map_err(fail)?;
        memory
            .write(&mut store, ptr as usize, pixels)
            .map_err(fail)?;
        apply
            .call(&mut store, (ptr, width as u32, height as u32))
            .map_err(fail)?;
        memory.read(&store, ptr as usize, pixels).map_err(fail)?;
        Ok(())
    }
}
