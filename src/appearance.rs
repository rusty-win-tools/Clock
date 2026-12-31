use clock::store::save;
use std::{fs, io, path::Path};

#[derive(Default, serde::Serialize, serde::Deserialize)]
enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Appearance {
    theme: Theme,
    compact: bool,
}

pub fn appearance(file: &Path, update: Option<Appearance>) -> io::Result<Appearance> {
    use std::io::Read;
    if let Some(next) = update {
        save(file, serde_json::to_vec(&next)?)?;
        return Ok(next);
    }
    let input = match fs::File::open(file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Appearance::default()),
        result => result?,
    };
    let mut bytes = Vec::new();
    input.take(1025).read_to_end(&mut bytes)?;
    if bytes.len() > 1024 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Window preferences are too large.",
        ));
    }
    Ok(serde_json::from_slice(&bytes)?)
}
