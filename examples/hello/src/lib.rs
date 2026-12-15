use wavedot_plugin_api::*;

struct Hello;
pub fn plugin() -> Box<dyn Plugin> {
    Box::new(Hello)
}

#[async_trait]
impl Plugin for Hello {
    fn manifest(&self) -> Manifest {
        Manifest {
            section: Some("My recordings"),
            fields: vec![Field::new("url", "HTTPS audio URL")],
            ..Manifest::new("hello", "My source", env!("CARGO_PKG_VERSION"))
        }
    }
    async fn load(&self, ctx: &Context) -> Result<()> {
        ensure!(
            Stream::remote(ctx.setting("url")?)?.url.scheme() == "https",
            "HTTPS required"
        );
        Ok(())
    }
    async fn list(&self, _: &Context, _: Query<'_>, _: Option<&str>) -> Result<Page> {
        Ok(Page::new([Track::new(
            "intro",
            "Introduction",
            "My source",
        )]))
    }
    async fn resolve(&self, ctx: &Context, key: &str) -> Result<Stream> {
        ensure!(key == "intro", "Unknown track");
        Stream::remote(ctx.setting("url")?)
    }
}
