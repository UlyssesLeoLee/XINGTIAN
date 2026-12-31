trait HtmlSink { fn parse(&self, s: &str) -> String; }
struct Bad;
impl HtmlSink for Bad { fn parse(&self, s: i32) -> u32 { 0 } }
fn main() {}
