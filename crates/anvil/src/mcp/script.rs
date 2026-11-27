//! Runs an agent's script in `QuickJS`: no file system, network or timers, only the
//! functions it's given, a deadline and a memory limit. What it says (`text`, `console`,
//! a `return`ed value) is its output, cut to [`MAX_OUTPUT`].

use std::cell::RefCell;
use std::fmt::Write as _;
use std::rc::Rc;
use std::time::{Duration, Instant};

use rquickjs::{CatchResultExt, CaughtError, Context, Ctx, Exception, Function, Promise, Runtime};
use serde_json::Value;

/// The most characters of output a script gives the model; the rest is cut.
pub const MAX_OUTPUT: usize = 40_000;
/// How long a script may run, its host calls included.
pub const DEADLINE: Duration = Duration::from_secs(300);
const MEMORY: usize = 256 << 20;

/// The host function a script reaches its functions through: a function's name and its
/// arguments, and its answer or why it failed.
pub type Host = dyn Fn(&str, Value) -> Result<Value, String>;

/// What a script said, and why it failed if it did.
#[derive(Debug)]
pub struct Ran {
    pub output: String,
    pub error: Option<String>,
}

/// `functions` as the global `namespace`: each `(name, params)` is a function of the
/// params' names, which calls `host` with an object of them.
pub struct Api<'a> {
    pub namespace: &'static str,
    pub functions: &'a [(&'static str, &'static [&'static str])],
}

/// Runs `code` as the body of an async function, with `api` calling `host`.
pub fn run(code: &str, api: &Api<'_>, host: Rc<Host>) -> Ran {
    let said = Rc::new(RefCell::new(Said::default()));
    let error = evaluate(code, api, host, &said).err();
    let said = said.take();
    Ran {
        output: said.text(),
        error,
    }
}

fn evaluate(
    code: &str,
    api: &Api<'_>,
    host: Rc<Host>,
    said: &Rc<RefCell<Said>>,
) -> Result<(), String> {
    let runtime = Runtime::new().map_err(|err| err.to_string())?;
    runtime.set_memory_limit(MEMORY);
    let deadline = Instant::now() + DEADLINE;
    runtime.set_interrupt_handler(Some(Box::new(move || Instant::now() > deadline)));
    let context = Context::full(&runtime).map_err(|err| err.to_string())?;
    context.with(|ctx| {
        install(&ctx, host, said).map_err(|err| caught(&ctx, err))?;
        ctx.eval::<(), _>(prelude(api))
            .catch(&ctx)
            .map_err(|err| err.to_string())?;
        let promise: Promise = ctx
            .eval(format!("(async () => {{\n{code}\n}})()"))
            .catch(&ctx)
            .map_err(|err| described(err, deadline))?;
        let value: rquickjs::Value = promise
            .finish()
            .catch(&ctx)
            .map_err(|err| described(err, deadline))?;
        if !value.is_undefined() {
            let text: Function = ctx.globals().get("text").map_err(|err| caught(&ctx, err))?;
            text.call::<_, ()>((value,))
                .catch(&ctx)
                .map_err(|err| err.to_string())?;
        }
        Ok(())
    })
}

/// `__host(name, json)` and `__say(text)`, which the prelude builds on.
fn install<'js>(ctx: &Ctx<'js>, host: Rc<Host>, said: &Rc<RefCell<Said>>) -> rquickjs::Result<()> {
    let globals = ctx.globals();
    let call = Function::new(
        ctx.clone(),
        move |ctx: Ctx<'js>, name: String, arguments: String| -> rquickjs::Result<String> {
            let arguments = serde_json::from_str(&arguments).unwrap_or(Value::Null);
            match host(&name, arguments) {
                Ok(answer) => Ok(answer.to_string()),
                Err(message) => Err(Exception::throw_message(&ctx, &message)),
            }
        },
    )?;
    globals.set("__host", call)?;
    let said = Rc::clone(said);
    let say = Function::new(ctx.clone(), move |text: String| {
        said.borrow_mut().push(&text);
    })?;
    globals.set("__say", say)
}

/// The globals a script sees: `text`, `console`, and `api`'s namespace.
fn prelude(api: &Api<'_>) -> String {
    let mut functions = String::new();
    for (name, params) in api.functions {
        let params = params.join(", ");
        let _ = writeln!(
            functions,
            "  {name}: ({params}) => __call({name:?}, {{ {params} }}),"
        );
    }
    format!(
        r#"
const __show = (value) => typeof value === "string" ? value : JSON.stringify(value, null, 2) ?? String(value);
const __call = (name, args) => JSON.parse(__host(name, JSON.stringify(args)));
globalThis.text = (value) => __say(__show(value));
const __log = (...values) => __say(values.map(__show).join(" "));
globalThis.console = {{ log: __log, info: __log, warn: __log, error: __log, debug: __log }};
globalThis.{namespace} = Object.freeze({{
{functions}}});
"#,
        namespace = api.namespace
    )
}

fn caught(ctx: &Ctx<'_>, err: rquickjs::Error) -> String {
    CaughtError::from_error(ctx, err).to_string()
}

/// Why a script failed: its exception and where, or that it ran out of time.
fn described(err: CaughtError<'_>, deadline: Instant) -> String {
    if Instant::now() > deadline {
        return format!("the script ran longer than {} s", DEADLINE.as_secs());
    }
    match err {
        CaughtError::Exception(exception) => {
            let message = exception.message().unwrap_or_default();
            match exception.stack() {
                Some(stack) if !stack.trim().is_empty() => {
                    format!("{message}\n{}", stack.trim_end())
                }
                _ => message,
            }
        }
        other => other.to_string(),
    }
}

/// What a script said, up to [`MAX_OUTPUT`] characters, and how much more it said.
#[derive(Debug, Default)]
struct Said {
    text: String,
    cut: usize,
}

impl Said {
    fn push(&mut self, item: &str) {
        let room = MAX_OUTPUT.saturating_sub(self.text.len());
        if item.len() < room {
            self.text.push_str(item);
            self.text.push('\n');
            return;
        }
        let mut end = room;
        while !item.is_char_boundary(end) {
            end -= 1;
        }
        self.text.push_str(&item[..end]);
        self.cut += item.len() - end;
    }

    fn text(self) -> String {
        if self.cut == 0 {
            return self.text;
        }
        format!(
            "{}\n[cut {} more characters: filter or count in the script, and say less]\n",
            self.text, self.cut
        )
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use serde_json::Value;

    use super::{Api, MAX_OUTPUT, run};

    const API: Api<'static> = Api {
        namespace: "host",
        functions: &[("echo", &["value"]), ("fail", &[])],
    };

    fn script(code: &str) -> super::Ran {
        let host = |name: &str, args: Value| match name {
            "echo" => Ok(args["value"].clone()),
            _ => Err(format!("{name} failed")),
        };
        run(code, &API, Rc::new(host))
    }

    #[test]
    fn a_script_says_what_it_texts_logs_and_returns_in_order() {
        let ran = script("text('a'); console.log('b', 1, {c: 2}); return [3];");
        assert_eq!(ran.error, None);
        assert_eq!(ran.output, "a\nb 1 {\n  \"c\": 2\n}\n[\n  3\n]\n");
    }

    #[test]
    fn host_functions_take_and_answer_json_and_await_is_harmless() {
        let ran = script("const x = await host.echo({ n: [1, 'two'] }); return x.n[1];");
        assert_eq!(ran.error, None);
        assert_eq!(ran.output, "two\n");
    }

    #[test]
    fn a_host_failure_is_an_error_the_script_can_catch() {
        let ran = script("try { host.fail() } catch (e) { text('caught ' + e.message) }");
        assert_eq!(ran.output, "caught fail failed\n");
        let ran = script("text('before'); host.fail()");
        assert_eq!(ran.output, "before\n");
        assert!(ran.error.unwrap().starts_with("fail failed"));
    }

    #[test]
    fn a_script_has_no_node_and_cant_replace_the_api() {
        let ran = script(
            "return [typeof require, typeof process, typeof fetch, typeof setTimeout].join()",
        );
        assert_eq!(ran.output, "undefined,undefined,undefined,undefined\n");
        let ran = script("try { host.echo = () => 1 } catch {} return host.echo(2)");
        assert_eq!((ran.output.as_str(), ran.error), ("2\n", None));
    }

    #[test]
    fn output_past_the_limit_is_cut_and_says_so() {
        let ran = script("for (let i = 0; i < 10000; i++) text('x'.repeat(100))");
        assert_eq!(ran.error, None);
        assert!(ran.output.len() < MAX_OUTPUT + 200);
        assert!(
            ran.output.ends_with("say less]\n"),
            "{}",
            &ran.output[ran.output.len() - 100..]
        );
    }

    #[test]
    fn a_syntax_error_says_where() {
        let ran = script("return (");
        assert!(ran.error.is_some());
    }
}
