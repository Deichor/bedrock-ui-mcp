//! Writes pictures and reports: `<out>/<screen>/<form>.png` and `.json` beside it.

use std::path::Path;

use serde_json::{Value, json};

use crate::client::Client;
use crate::forms::Form;
use crate::interact::{self, Script};
use crate::packs::Pack;
use crate::report;
use crate::rules::{Hit, Rules};
use crate::screen::Screen;

/// The packs to draw with, after the rules changed them.
pub struct Scene {
    pub packs: Vec<Pack>,
    pub rules: Rules,
    pub hits: Vec<Hit>,
    /// Pack files the engine skipped or could not read.
    pub notes: Vec<String>,
}

impl Scene {
    fn client(&self, screen: &Screen) -> Result<Client, String> {
        Client::new(&self.packs, self.rules.smooth_font(), screen)
    }

    fn report(&self, client: &Client, form: &Form, screen: &Screen) -> Value {
        let mut report = report::form(client, form, screen, &self.rules, &self.hits);
        report["pack_notes"] = json!(self.notes);
        report
    }
}

/// Draws every form at every screen size and prints one line per picture. A form that cannot be
/// drawn prints its error and does not stop the others.
pub fn all(scene: &Scene, forms: &[Form], screens: &[Screen], out: &Path) -> Result<(), String> {
    for screen in screens {
        let mut client = scene.client(screen)?;
        let dir = out.join(&screen.name);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for form in forms {
            let line = one(scene, &mut client, form, screen, &dir)
                .unwrap_or_else(|e| json!({"form": form.name, "screen": screen.name, "error": e}));
            println!("{line}");
        }
    }
    Ok(())
}

fn one(scene: &Scene, client: &mut Client, form: &Form, screen: &Screen, dir: &Path) -> Result<Value, String> {
    client.reload_packs();
    client.open(&form.json)?;
    let image = client.settled()?;
    if client.layout().is_none() {
        return Err("the form drew nothing: the engine has no template for it".into());
    }
    let (png, json) = (dir.join(format!("{}.png", form.name)), dir.join(format!("{}.json", form.name)));
    image.save(&png).map_err(|e| format!("{}: {e}", png.display()))?;
    write(&json, &scene.report(client, form, screen))?;
    Ok(json!({"form": form.name, "screen": screen.name, "png": png, "report": json}))
}

/// Plays a script on the first form; its frames and `report.json` go to `out`.
pub fn interaction(scene: &Scene, forms: &[Form], screen: &Screen, script: &Script, out: &Path) -> Result<(), String> {
    let mut client = scene.client(screen)?;
    let played = interact::run(&mut client, forms, script, &scene.rules, out)?;
    // The report describes the form that is open when the script ends.
    let form = forms.iter().find(|form| played["open_at_end"] == form.name.as_str()).unwrap_or(&forms[0]);
    let mut all = scene.report(&client, form, screen);
    all["interaction"] = played;
    let path = out.join("report.json");
    write(&path, &all)?;
    println!("{}", json!({"form": form.name, "screen": screen.name, "report": path}));
    Ok(())
}

fn write(path: &Path, value: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}
