//! jsonui-render render   --pack P... --form F... --out DIR [--size S]... [--only a,b*] [--rules R]
//! jsonui-render interact --pack P... --form F --out DIR --do ACTION... [--size S] [--touch] [--rules R]
//! jsonui-render rules
//!
//! P: pack folder or .mcpack/.zip, lowest first. F: form file or a folder of them (see forms.rs).
//! S: see screen.rs. R: see rules/mod.rs. ACTION: see interact/mod.rs.

use std::path::PathBuf;

use crate::forms::Form;
use crate::packs::Pack;
use crate::render::{self, Scene};
use crate::rules::Rules;
use crate::screen::Screen;
use crate::{interact, rules};

struct Args {
    packs: Vec<PathBuf>,
    forms: Vec<PathBuf>,
    out: PathBuf,
    sizes: Vec<String>,
    only: Vec<String>,
    rules: String,
    actions: Vec<String>,
    touch: bool,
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
    };
    while let Some(flag) = it.next() {
        if flag == "--touch" {
            a.touch = true;
            continue;
        }
        let value = it.next().ok_or(format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--pack" => a.packs.push(value.into()),
            "--form" => a.forms.push(value.into()),
            "--out" => a.out = value.into(),
            "--size" => a.sizes.push(value),
            "--only" => a.only.extend(value.split(',').map(str::to_owned)),
            "--rules" => a.rules = value,
            "--do" => a.actions.push(value),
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
        "render" => {
            let screens = args.sizes.iter().map(|s| Screen::parse(s)).collect::<Result<Vec<_>, _>>()?;
            render::all(&scene(&args)?, &forms(&args)?, &screens, &out(&args)?)
        }
        "interact" => {
            let forms = forms(&args)?;
            let [form] = forms.as_slice() else {
                return Err(format!("interact takes one form, got {}", forms.len()));
            };
            let script = args.actions.iter().map(|a| interact::Action::parse(a)).collect::<Result<Vec<_>, _>>()?;
            let screen = Screen::parse(&args.sizes[0])?;
            let options = interact::Options { touch: args.touch };
            render::interaction(&scene(&args)?, form, &screen, &script, &options, &out(&args)?)
        }
        "" => Err("no command; see engine/src/cli.rs".into()),
        other => Err(format!("unknown command {other}")),
    }
}

fn scene(args: &Args) -> Result<Scene, String> {
    let rules = Rules::parse(&args.rules)?;
    let mut packs = args.packs.iter().map(|p| Pack::load(p)).collect::<Result<Vec<_>, _>>()?;
    let hits = rules.apply_to_packs(&mut packs);
    rules.apply_to_engine();
    Ok(Scene { packs, rules, hits })
}

fn forms(args: &Args) -> Result<Vec<Form>, String> {
    let wanted = |name: &str| {
        args.only.is_empty()
            || args.only.iter().any(|o| o == name || o.strip_suffix('*').is_some_and(|start| name.starts_with(start)))
    };
    let mut all = Vec::new();
    for path in &args.forms {
        all.extend(Form::load(path)?.into_iter().filter(|f| wanted(&f.name)));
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
