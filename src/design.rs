//! Tudo o que a janela Personalizar muda no fundo 3D. As chaves sao as mesmas da versao em C#. Porcentagens: 100 e o normal.
use crate::{settings::{self, text}, theme::Rgb};

/// Opcoes de uma lista: o nome no settings.ini e a posicao na lista valem para todas.
macro_rules! list {
    ($name:ident, $normal:ident, $key:literal, $($v:ident = $s:literal),*) => {
        #[derive(Clone, Copy, PartialEq, Debug)]
        pub enum $name { $($v),* }
        impl $name {
            pub fn load() -> $name { match text($key).unwrap_or_default().to_lowercase().as_str() { $($s => $name::$v,)* _ => $name::$normal } }
            #[allow(dead_code)] // nem toda lista e gravada por aqui
            pub fn save(self) { settings::set($key, Some(match self { $($name::$v => $s),* })) }
        }
    };
}
list!(Motion, Off, "fundo", Off = "desligado", Calm = "calmo", Strong = "forte", Still = "parado");
list!(Scenery, Land, "fundo_tipo", Land = "paisagem", Image = "imagem", Cover = "capa", Original = "original");
list!(TitleFx, Every, "fundo_efeito", Off = "desligado", Neon = "neon", Flame = "chama", Chrome = "cromado", Every = "rodizio");
list!(Fit, Fill, "fundo_ajuste", Fill = "preencher", Whole = "ajustar", Real = "real");
list!(Corner, LowRight, "relogio", LowRight = "inferiordireito", LowLeft = "inferioresquerdo", TopRight = "superiordireito", TopLeft = "superioresquerdo", Hidden = "oculto");

pub fn flag(key: &str) -> bool { text(key).as_deref() != Some("nao") }
pub fn num(key: &str, normal: i32, min: i32, max: i32) -> i32 { text(key).and_then(|v| v.parse::<i32>().ok()).map_or(normal, |v| v.clamp(min, max)) }
pub fn hex(s: &str) -> Option<Rgb> {
    let s = s.trim_start_matches('#');
    if s.len() != 6 { return None }
    u32::from_str_radix(s, 16).ok().map(|v| Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

#[derive(Clone, PartialEq)]
pub struct Design {
    pub scenery: Scenery, pub file: String, pub fit: Fit, pub dim: i32, pub blur: i32,
    pub fx: TitleFx, pub name_size: i32, pub name_x: i32, pub name_y: i32, pub ring: bool, pub ring_text: String, pub ring_speed: i32, pub orbs: bool, pub beat: i32,
    pub panel: bool, pub panel_size: i32, pub panel_solid: i32, pub clock: Corner, pub clock_size: i32,
    pub clip: bool, pub clip_dim: i32, pub clip_tint: i32, pub clip_smoke: i32, pub color: Option<Rgb>, pub place: Option<(i32, i32)>,
}

/// Chaves que "Restaurar o padrao" apaga. Fundo, imagem e movimento ficam.
pub const KEYS: [&str; 22] = ["fundo_ajuste", "fundo_escurecer", "fundo_desfoque", "fundo_efeito", "nome_tamanho", "nome_x", "nome_y", "anel", "anel_texto", "anel_velocidade", "esferas", "ritmo", "painel", "painel_tamanho", "painel_solidez", "relogio", "relogio_tamanho", "clipe_escurecer", "clipe_cor", "clipe_fumaca", "fundo_cor", "fundo_lugar"];

impl Design {
    pub fn load() -> Design {
        Design {
            scenery: Scenery::load(), file: text("fundo_imagem").unwrap_or_default(), fit: Fit::load(), dim: num("fundo_escurecer", 0, 0, 90), blur: num("fundo_desfoque", 0, 0, 100),
            fx: TitleFx::load(), name_size: num("nome_tamanho", 100, 50, 130), name_x: num("nome_x", 0, -50, 50), name_y: num("nome_y", 0, -50, 50),
            ring: flag("anel"), ring_text: text("anel_texto").unwrap_or_default(), ring_speed: num("anel_velocidade", 100, 0, 300), orbs: flag("esferas"), beat: num("ritmo", 100, 0, 150),
            panel: flag("painel"), panel_size: num("painel_tamanho", 100, 60, 170), panel_solid: num("painel_solidez", 100, 15, 100),
            clock: Corner::load(), clock_size: num("relogio_tamanho", 100, 50, 200),
            clip: flag("clipe"), clip_dim: num("clipe_escurecer", 72, 0, 90), clip_tint: num("clipe_cor", 20, 0, 100), clip_smoke: num("clipe_fumaca", 80, 0, 100),
            color: text("fundo_cor").and_then(|s| hex(&s)),
            place: text("fundo_lugar").and_then(|s| { let (x, y) = s.split_once(',')?; Some((x.trim().parse().ok()?, y.trim().parse().ok()?)) }),
        }
    }
}

fn presets_file() -> std::path::PathBuf {
    settings::dir().join("presets.ini")
}

/// Apply a built-in look preset or the saved custom preset from `presets.ini`.
pub fn apply_preset(name: &str) {
    match name {
        "default" => settings::set_many(&KEYS.iter().map(|k| (*k, None)).collect::<Vec<_>>()),
        "minimal" => settings::set_many(&[
            ("estilo", Some("padrao")), ("fundo_tipo", Some("original")), ("fundo_efeito", Some("desligado")),
            ("anel", Some("nao")), ("esferas", Some("nao")), ("painel_tamanho", Some("90")),
            ("painel_solidez", Some("85")), ("relogio", Some("oculto")), ("music_tunnel", None),
        ]),
        "glass" => settings::set_many(&[
            ("estilo", Some("glass")), ("fundo_tipo", Some("capa")), ("fundo_desfoque", Some("35")),
            ("fundo_escurecer", Some("25")), ("fundo_efeito", Some("neon")), ("anel", Some("sim")),
            ("esferas", Some("sim")), ("painel_solidez", Some("70")), ("relogio", Some("inferiordireito")),
        ]),
        "cinema" => settings::set_many(&[
            ("estilo", Some("glass")), ("fundo_tipo", Some("original")), ("fundo_efeito", Some("desligado")),
            ("clipe", Some("sim")), ("clipe_escurecer", Some("45")), ("clipe_fumaca", Some("60")),
            ("painel_tamanho", Some("85")), ("painel_solidez", Some("65")), ("relogio", Some("oculto")),
        ]),
        "cover_match" => settings::set_many(&[
            ("cor", Some("capa")), ("fundo_cor", None), ("fundo_tipo", Some("capa")),
            ("fundo_efeito", Some("rodizio")), ("anel", Some("sim")), ("esferas", Some("sim")),
            ("clipe_cor", Some("45")), ("painel_solidez", Some("90")),
        ]),
        "custom" => {
            if let Ok(content) = std::fs::read_to_string(presets_file()) {
                let pairs: Vec<(String, String)> = content.trim_start_matches('\u{feff}').lines()
                    .filter_map(|l| l.split_once('='))
                    .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
                    .filter(|(k, _)| KEYS.contains(&k.as_str()) || matches!(k.as_str(), "estilo" | "cor" | "fundo_tipo" | "clipe" | "lyrics" | "art_motion" | "music_tunnel"))
                    .collect();
                let refs: Vec<(&str, Option<&str>)> = pairs.iter().map(|(k, v)| (k.as_str(), (!v.is_empty()).then_some(v.as_str()))).collect();
                if !refs.is_empty() { settings::set_many(&refs); }
            }
        }
        _ => {}
    }
}

/// Persist the current visual configuration to `presets.ini` so it can be restored anytime.
pub fn save_custom_preset() {
    let mut all: Vec<&str> = KEYS.to_vec();
    all.extend(["estilo", "cor", "fundo_tipo", "clipe", "lyrics", "art_motion", "music_tunnel"]);
    let mut out = String::new();
    for key in all {
        if let Some(v) = text(key) {
            out.push_str(&format!("{key}={v}\r\n"));
        }
    }
    let tmp = presets_file().with_extension("tmp");
    if std::fs::write(&tmp, out).is_ok() {
        let _ = std::fs::rename(&tmp, presets_file());
    }
}

pub fn delete_custom_preset() {
    let p = presets_file();
    if p.is_file() {
        let _ = std::fs::remove_file(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_list_has_no_duplicates() {
        let mut seen = std::collections::HashSet::new();
        for k in KEYS { assert!(seen.insert(k), "duplicate key {k}"); }
    }
}
