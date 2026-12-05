//! Full equipment inventory, separate from the network address registry.
use std::{collections::{BTreeMap, BTreeSet}, fs, io::Write, path::Path};
use anyhow::{Context, Result, bail, ensure};
use crate::{core::CommandOutput, support::csv};
use super::device::normalize_mac;

pub(super) const FIELDS: [&str; 31] = ["FechaInventario", "EquipoId", "NombreEquipo", "NumeroSerie", "UUID", "Fabricante", "Modelo", "TipoEquipo", "UsuarioActual", "DominioOGrupo", "Windows", "Arquitectura", "UltimoArranque", "BIOS", "PlacaBase", "CPU", "NucleosFisicos", "ProcesadoresLogicos", "RAM_GB", "ModulosRAM", "Discos", "DiscoSistemaTotal_GB", "DiscoSistemaLibre_GB", "GPU", "Monitores", "DireccionesIPv4", "DireccionesMAC", "Antivirus", "TPM", "ArranqueSeguro", "EjecutadoComoAdmin"];
pub(super) type Record = BTreeMap<String, String>;

fn parse(text: &str, delimiter: char) -> Result<Vec<Vec<String>>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut closed = false;
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') { chars.next(); field.push('"'); }
                else { quoted = false; closed = true; }
            } else { field.push(c); }
        } else if c == delimiter {
            row.push(std::mem::take(&mut field)); closed = false;
        } else if c == '\r' || c == '\n' {
            if c == '\r' && chars.peek() == Some(&'\n') { chars.next(); }
            row.push(std::mem::take(&mut field));
            if row.iter().any(|v| !v.is_empty()) { rows.push(std::mem::take(&mut row)); } else { row.clear(); }
            closed = false;
        } else if c == '"' && field.is_empty() && !closed { quoted = true; }
        else { ensure!(!closed && c != '"', "CSV: comillas inválidas cerca del registro {}", rows.len()+1); field.push(c); }
    }
    ensure!(!quoted, "CSV: campo entre comillas sin cerrar");
    if !row.is_empty() || !field.is_empty() || closed {
        row.push(field); if row.iter().any(|v| !v.is_empty()) { rows.push(row); }
    }
    Ok(rows)
}

fn read_text(path: &Path) -> Result<String> {
    let bytes = fs::read(path).with_context(|| format!("No se pudo leer {}", path.display()))?;
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        ensure!((bytes.len()-2)%2 == 0, "CSV: UTF-16 incompleto");
        let le = bytes[0] == 0xff;
        let units = bytes[2..].chunks_exact(2).map(|p| if le { u16::from_le_bytes([p[0],p[1]]) } else { u16::from_be_bytes([p[0],p[1]]) }).collect::<Vec<_>>();
        return Ok(String::from_utf16(&units)?);
    }
    Ok(String::from_utf8(bytes).context("CSV: utiliza UTF-8 o UTF-16 con BOM")?)
}

pub(super) fn import(path: &Path) -> Result<Vec<Record>> {
    let text = read_text(path)?;
    let mut decoded = None;
    for separator in [',',';','\t'] {
        if let Ok(rows) = parse(&text, separator) {
            if rows.first().is_some_and(|header| FIELDS.iter().all(|f| header.iter().any(|h| h.trim().eq_ignore_ascii_case(f)))) {
                decoded = Some(rows); break;
            }
        }
    }
    let mut rows = decoded.context("CSV: faltan columnas del inventario de equipos o el formato es inválido")?.into_iter();
    let header = rows.next().context("CSV vacío")?;
    let names = header.iter().map(|h| h.trim().to_owned()).collect::<Vec<_>>();
    let unique = names.iter().map(|n| n.to_ascii_lowercase()).collect::<BTreeSet<_>>();
    ensure!(unique.len()==names.len() && names.iter().all(|n| !n.is_empty()), "CSV: cabeceras duplicadas o vacías");
    let mut records = Vec::new();
    let mut seen = BTreeSet::new();
    for (i,row) in rows.enumerate() {
        ensure!(row.len()==names.len(), "CSV: registro {} tiene {} campos, se esperaban {}", i+2, row.len(), names.len());
        let record: Record = names.iter().cloned().zip(row).map(|(k,v)| {
            let key = FIELDS.iter().find(|f| k.eq_ignore_ascii_case(f)).map(|f| (*f).to_owned()).unwrap_or(k);
            (key,v)
        }).collect();
        let id = get(&record,"EquipoId").trim().to_ascii_lowercase();
        ensure!(!id.is_empty(), "CSV: EquipoId vacío en registro {}", i+2);
        ensure!(seen.insert(id), "CSV: EquipoId duplicado en registro {}", i+2);
        records.push(record);
    }
    ensure!(!records.is_empty(), "CSV: no contiene equipos");
    Ok(records)
}

pub(super) fn load(path: &Path) -> Result<Vec<Record>> {
    if !path.exists() { return Ok(Vec::new()); }
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}
pub(super) fn save(path: &Path, records: &[Record]) -> Result<()> {
    let parent = path.parent().context("Ruta de inventario inválida")?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer_pretty(&mut temp, records)?;
    temp.flush()?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|e| e.error)?;
    Ok(())
}
pub(super) fn get<'a>(r: &'a Record, key: &str) -> &'a str {
    r.get(key).map(String::as_str).unwrap_or("")
}
pub(super) fn macs(r: &Record) -> Vec<String> {
    let mut found = BTreeSet::new();
    for token in get(r,"DireccionesMAC").split(|c: char| !(c.is_ascii_hexdigit() || c==':' || c=='-')) {
        if let Ok(mac) = normalize_mac(token) { if mac!="00:00:00:00:00:00" && mac!="FF:FF:FF:FF:FF:FF" { found.insert(mac); } }
    }
    found.into_iter().collect()
}
fn safe(text: &str) -> String { text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect() }
fn cell(text: &str, max: usize) -> String {
    let value = safe(text);
    if value.chars().count() > max { format!("{}…",value.chars().take(max.saturating_sub(1)).collect::<String>()) } else { value }
}
pub(super) fn list(records: &[Record], args: &[String]) -> Result<CommandOutput> {
    if args.iter().any(|a| a=="--json") { return Ok(CommandOutput::ok(format!("{}\n",serde_json::to_string_pretty(records)?))); }
    if args.iter().any(|a| a=="--csv") {
        let extra = records.iter().flat_map(|r| r.keys()).filter(|k| !FIELDS.contains(&k.as_str())).cloned().collect::<BTreeSet<_>>();
        let columns = FIELDS.iter().copied().chain(extra.iter().map(String::as_str)).collect::<Vec<_>>();
        let mut out = columns.iter().map(|c| csv::escape(c)).collect::<Vec<_>>().join(",");
        out.push('\n');
        for record in records { out.push_str(&columns.iter().map(|c| csv::escape(get(record,c))).collect::<Vec<_>>().join(",")); out.push('\n'); }
        return Ok(CommandOutput::ok(out));
    }
    let mut out = format!("INVENTARIO DE EQUIPOS: {}\n",records.len());
    out.push_str("EQUIPO ID         NOMBRE                    MODELO                    RAM GB\n");
    for r in records {
        out.push_str(&format!("{:<16}  {:<24}  {:<24}  {}\n",cell(get(r,"EquipoId"),16),cell(get(r,"NombreEquipo"),24),cell(get(r,"Modelo"),24),safe(get(r,"RAM_GB"))));
    }
    Ok(CommandOutput::ok(out))
}
pub(super) fn show(records: &[Record], query: &str, args: &[String]) -> Result<Option<CommandOutput>> {
    let mac = normalize_mac(query).ok();
    let matches = records.iter().filter(|r| ["EquipoId","NombreEquipo","NumeroSerie","UUID"].iter().any(|k| get(r,k).trim().eq_ignore_ascii_case(query))
        || mac.as_ref().is_some_and(|m| macs(r).contains(m))).collect::<Vec<_>>();
    if matches.is_empty() { return Ok(None); }
    if matches.len()>1 { bail!("Coincidencia ambigua: utiliza EquipoId"); }
    let r = matches[0];
    if args.iter().any(|a| a=="--json") { return Ok(Some(CommandOutput::ok(format!("{}\n",serde_json::to_string_pretty(r)?)))); }
    let mut out = String::from("EQUIPO — INVENTARIO\n");
    for key in FIELDS.iter().copied().chain(r.keys().map(String::as_str).filter(|k| !FIELDS.contains(k))) {
        let value = safe(get(r,key));
        out.push_str(&format!("{key}: {}\n",if value.is_empty() {"—"} else {&value}));
    }
    Ok(Some(CommandOutput::ok(out)))
}
