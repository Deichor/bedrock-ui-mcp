//! bedrock-ui-engine render   --pack P... --form F... --out DIR [--size S]... [--only a,b*] [--rules R]
//!                        [--control NAMESPACE.NAME [--props JSON]]
//!   --control draws only that control, with the form as its data and the properties in JSON set on it.
//! bedrock-ui-engine interact --pack P... --form F... --out DIR --do ACTION... [--script FILE] [--size S] [--touch] [--rules R]
//!   opens the first form; the script's "next" can open the others.
//! bedrock-ui-engine controls --pack P... [--filter TEXT] [--vanilla]
//! bedrock-ui-engine rules
//!
//! P: pack folder or .mcpack/.zip, lowest first. F: form file or a folder of them (see forms.rs).
//! S: see screen.rs. R: see rules/mod.rs. ACTION, FILE: see interact/script.rs.

use std::path::PathBuf;

use serde_json::{Value, json};

use crate::controls::Controls;
use crate::forms::Form;
use crate::interact::Script;
use crate::packs::Pack;
use crate::render::{self, Scene};
use crate::rules::{self, Rules};
use crate::screen::Screen;

struct Args {
    packs: Vec<PathBuf>,
    forms: Vec<PathBuf>,
    out: PathBuf,
    sizes: Vec<String>,
    only: Vec<String>,
    rules: String,
    actions: Vec<String>,
    touch: bool,
    control: Option<String>,
    props: Value,
    filter: String,
    vanilla: bool,
    script: Option<PathBuf>,
}

fn parse(mut it: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut a = Args {
        packs: Vec::new(),
        forms: Vec::new(),
        out: PathBuf::new(),
        sizes: Vec::new(),
        only: Vec::new(),
        rules: "all".into(),
        actions: Vec::new(),
        touch: false,
        control: None,
        props: json!({}),
        filter: String::new(),
        vanilla: false,
        script: None,
    };
    while let Some(flag) = it.next() {
        match flag.as_str() {
            "--touch" => {
                a.touch = true;
                continue;
            }
            "--vanilla" => {
                a.vanilla = true;
                continue;
            }
            _ => {}
        }
        let value = it.next().ok_or(format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--pack" => a.packs.push(value.into()),
            "--form" => a.forms.push(value.into()),
            "--out" => a.out = value.into(),
            "--size" => a.sizes.push(value),
            "--only" => a.only.extend(value.split(',').map(str::to_owned)),
            "--rules" => a.rules = value,
            "--control" => a.control = Some(value),
            "--props" => {
                let props = serde_json::from_str(&value).map_err(|e| format!("--props: {e}"))?;
                a.props = Some(props).filter(Value::is_object).ok_or("--props must be a JSON object")?;
            }
            "--filter" => a.filter = value,
            "--do" => a.actions.push(value),
            "--script" => a.script = Some(value.into()),
            other => return Err(format!("unknown flag {other}")),
        }
    }
    if a.sizes.is_empty() {
        a.sizes.push("pc-1080p".into());
    }
    Ok(a)
}

pub fn run() -> Result<(), String> {
    let mut it = std::env::args().skip(1);
    let command = it.next().unwrap_or_default();
    let args = parse(it)?;
    match command.as_str() {
        "rules" => {
            println!("{}", rules::list());
            Ok(())
        }
        "controls" => {
            let controls = Controls::load(&packs(&args)?)?;
            println!("{}", json!({"controls": controls.list(&args.filter, args.vanilla), "notes": controls.notes}));
            Ok(())
        }
        "render" => {
            let screens = args.sizes.iter().map(|s| Screen::parse(s)).collect::<Result<Vec<_>, _>>()?;
            render::all(&scene(&args)?, &forms(&args)?, &screens, &out(&args)?)
        }
        "interact" => {
            let screen = Screen::parse(&args.sizes[0])?;
            let mut script = args.script.as_deref().map(Script::load).transpose()?.unwrap_or_default();
            script.touch |= args.touch || screen.touch;
            script.actions.extend(args.actions.iter().cloned());
            render::interaction(&scene(&args)?, &forms(&args)?, &screen, &script, &out(&args)?)
        }
        "" => Err("no command; see engine/src/cli.rs".into()),
        other => Err(format!("unknown command {other}")),
    }
}

fn scene(args: &Args) -> Result<Scene, String> {
    let rules = Rules::parse(&args.rules)?;
    let mut packs = packs(args)?;
    let controls = Controls::load(&packs)?;
    if let Some(control) = &args.control {
        packs.push(controls.stage(control, &args.props)?);
    }
    let hits = rules.apply_to_packs(&mut packs);
    rules.apply_to_engine();
    Ok(Scene { packs, rules, hits, notes: controls.notes })
}

fn packs(args: &Args) -> Result<Vec<Pack>, String> {
    args.packs.iter().map(|p| Pack::load(p)).collect()
}

/// The forms to draw. In a folder a file that is not a form only prints its error.
fn forms(args: &Args) -> Result<Vec<Form>, String> {
    let wanted = |name: &str| {
        args.only.is_empty()
            || args.only.iter().any(|o| o == name || o.strip_suffix('*').is_some_and(|start| name.starts_with(start)))
    };
    if let (Some(control), true) = (&args.control, args.forms.is_empty()) {
        return Ok(vec![Form::parse(control, br#"{"type": "form", "title": "", "content": "", "buttons": []}"#)?]);
    }
    let mut all = Vec::new();
    for path in &args.forms {
        for (name, form) in Form::load(path)?.into_iter().filter(|(name, _)| wanted(name)) {
            match form {
                Ok(form) => all.push(form),
                Err(e) if path.is_dir() => println!("{}", json!({"form": name, "error": e})),
                Err(e) => return Err(e),
            }
        }
    }
    if all.is_empty() { Err("no forms to draw".into()) } else { Ok(all) }
}

fn out(args: &Args) -> Result<PathBuf, String> {
    if args.out.as_os_str().is_empty() {
        return Err("--out is missing".into());
    }
    std::fs::create_dir_all(&args.out).map_err(|e| format!("{}: {e}", args.out.display()))?;
    Ok(args.out.clone())
}
