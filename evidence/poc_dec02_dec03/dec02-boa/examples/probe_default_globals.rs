use boa_engine::{Context, Source};
fn main() {
    let mut ctx = Context::default();
    for name in ["queueMicrotask", "setTimeout", "document", "window"] {
        let code = format!("typeof globalThis.{}", name);
        let v = ctx.eval(Source::from_bytes(&code)).unwrap();
        println!("default_global_typeof_{}={}", name, v.to_string(&mut ctx).unwrap().to_std_string_escaped());
    }
}
