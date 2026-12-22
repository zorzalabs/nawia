use std::ops::ControlFlow;

use nawia_interp::Host;

use super::*;

/// Collects the lines of output.
struct Lines(Vec<String>);

impl Host for Lines {
    fn print(&mut self, line: &str) -> ControlFlow<()> {
        self.0.push(line.to_string());
        ControlFlow::Continue(())
    }

    fn max_depth(&self) -> usize {
        200
    }
}

#[test]
fn places_count_utf16_units() {
    // `ż` is 2 bytes and 1 unit, the astronaut is 11 bytes and 5 units.
    let offsets = Offsets::new("ż👩‍🚀x");
    assert_eq!(offsets.utf16(0), 0);
    assert_eq!(offsets.utf16(2), 1);
    assert_eq!(offsets.utf16(13), 6);
    assert_eq!(offsets.utf16(14), 7);
    // Inside of a character, and behind the end.
    assert_eq!(offsets.utf16(1), 0);
    assert_eq!(offsets.utf16(99), 7);
}

#[test]
fn a_message_has_its_places_help_and_text() {
    let source = "fn main() {\n  print(\"żółw👩‍🚀\" + 1)\n}\n";
    let json = check_json(source);
    // In front of the `+`, three letters take two bytes and one unit each,
    // and the astronaut takes 11 bytes and 5 units.
    let plus = source.find(" + ").unwrap() + 1 - 3 - 6;
    assert!(
        json.starts_with("[{\"severity\":\"error\",\"code\":\"E0303\""),
        "{json}"
    );
    assert!(
        json.contains(&format!("\"main\":{{\"from\":{plus},\"to\":{}", plus + 1)),
        "{json}"
    );
    assert!(json.contains("\"others\":[{\"from\":"), "{json}");
    assert!(json.contains("\"help\":[{\"message\":\"turn the other side into text\""));
    assert!(json.contains("\"insert\":\".to_string()\""), "{json}");
    // The rendered text, with colours and quotes written as JSON wants.
    assert!(
        json.contains("\"text\":\"\\u001b[1;31merror[E0303]"),
        "{json}"
    );
    assert!(json.contains("print(\\\"żółw👩‍🚀\\\" + 1)"), "{json}");
    // The same, for a phone.
    assert!(
        json.contains("\"narrow\":\"\\u001b[1;31merror[E0303]"),
        "{json}"
    );
}

#[test]
fn a_program_without_mistakes_has_no_messages() {
    assert_eq!(check_json("fn main() {\n  print(1)\n}\n"), "[]");
}

#[test]
fn formatting_keeps_broken_code() {
    assert_eq!(
        format("fn main(){print(1)}").as_deref(),
        Some("fn main() { print(1) }\n")
    );
    assert_eq!(format("fn main( {"), None);
}

#[test]
fn a_build_has_the_module_and_what_to_say_about_deep_calls() {
    let source = "fn down(n: Int) -> Int { down(n + 1) }\nfn main() {\n  print(down(0))\n}\n";
    let build = build(source);
    assert_eq!(build.messages(), "[]");
    let module = build.module().expect("a module");
    assert_eq!(&module[..4], b"\0asm");
    let too_deep = build.too_deep();
    assert!(
        too_deep.starts_with("{\"main\":\"panic: calls are nested too deeply\\n\\n  main.nwa:2:4")
    );
    // `down` and `main`, each by its number in the module.
    assert_eq!(
        too_deep.matches("calls are nested too deeply").count(),
        3,
        "{too_deep}"
    );
    assert!(too_deep.contains("main.nwa:1:4"), "{too_deep}");
}

#[test]
fn a_build_with_errors_has_no_module() {
    let build = build("fn main() {\n  print(x)\n}\n");
    assert!(build.module().is_none());
    assert!(build.messages().contains("E0201"));
    assert_eq!(build.too_deep(), "{}");
}

#[test]
fn the_interpreter_says_how_a_program_ended() {
    let mut lines = Lines(Vec::new());
    let ending = run_with("fn main() {\n  print(1)\n  print([1][3])\n}\n", &mut lines);
    assert_eq!(lines.0, ["1"]);
    assert!(ending.starts_with("panic: there is no item at index 3\n\n  main.nwa:3:9"));

    let source = "fn main() -> Result<Unit, String> {\n  Err(\"no luck\")\n}\n";
    assert_eq!(run_with(source, &mut lines), "error: no luck\n");

    let deep = "fn down(n: Int) -> Int { down(n + 1) }\nfn main() {\n  print(down(0))\n}\n";
    assert!(run_with(deep, &mut lines).contains("calls are nested too deeply"));
}
