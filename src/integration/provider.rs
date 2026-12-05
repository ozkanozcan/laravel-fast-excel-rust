use ::laravel::config::{Config, Env};
use ::laravel::container::Registrar;
use ::laravel::foundation::ServiceProvider;

use crate::fastexcel::FastExcel;
use crate::integration::config::FastExcelConfig;
use crate::options::Options;

/// Hands out [`FastExcel`] instances that start from the `fastexcel` config section.
///
/// Resolve it with `Inject<FastExcelFactory>` or `laravel::resolve::<FastExcelFactory>().await?`.
#[derive(Debug, Clone)]
pub struct FastExcelFactory {
    defaults: Options,
}

impl FastExcelFactory {
    /// A factory whose instances start from `defaults`.
    #[must_use]
    pub const fn new(defaults: Options) -> Self {
        Self { defaults }
    }

    /// A new [`FastExcel`] with the configured defaults, the counterpart of the PHP `fastexcel()` helper.
    #[must_use]
    pub fn make(&self) -> FastExcel {
        FastExcel::from_options(self.defaults.clone())
    }
}

impl FastExcel {
    /// A [`FastExcel`] with the settings of the application's `fastexcel` config section, or the defaults when
    /// [`FastExcelServiceProvider`] is not registered. Call it inside the application (a handler, a job).
    #[must_use]
    pub fn configured() -> Self {
        ::laravel::config()
            .get::<FastExcelConfig>()
            .map_or_else(Self::new, FastExcelConfig::make)
    }
}

/// Registers the `fastexcel` config section and the [`FastExcelFactory`] singleton.
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(laravel_fastexcel::FastExcelServiceProvider);
/// })
/// ```
///
/// The provider is optional: [`FastExcel::new`] needs no registration.
#[derive(Debug, Clone, Copy, Default)]
pub struct FastExcelServiceProvider;

impl ServiceProvider for FastExcelServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(async |app| {
            let settings = app.config().section::<FastExcelConfig>();

            Ok(FastExcelFactory::new(settings.options()))
        });
    }
}
