//! Read-only SCCA parser. Layout reference:
// https://github.com/libyal/libscca/blob/main/documentation/Windows%20Prefetch%20File%20(PF)%20format.asciidoc
use anyhow::{Context, Result, ensure, bail};
use crate::core::CommandOutput;
use std::fmt::Write;

const MAX_FILE: usize = 64 * 1024 * 1024;

#[derive(Debug, serde::Serialize)]
struct Parsed {
    version: u32,
    executable: String,
    hash: String,
    run_count: u32,
    run_times_utc: Vec<String>,
    references: Vec<String>,
}

fn u32_at(bytes: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(bytes.get(at..at+4).context("PF truncado")?.try_into()?))
}
fn u64_at(bytes: &[u8], at: usize) -> Result<u64> {
    Ok(u64::from_le_bytes(bytes.get(at..at+8).context("PF truncado")?.try_into()?))
}
fn utf16(bytes: &[u8]) -> Vec<u16> {
    bytes.chunks_exact(2).map(|v|u16::from_le_bytes([v[0],v[1]])).collect()
}
fn filetime(value: u64) -> Result<Option<String>> {
    if value == 0 { return Ok(None); }
    let seconds = i64::try_from(value / 10_000_000)? - 11_644_473_600;
    let nanos = ((value % 10_000_000) * 100) as u32;
    Ok(Some(chrono::DateTime::<chrono::Utc>::from_timestamp(seconds,nanos).context("FILETIME fuera de rango")?.to_rfc3339()))
}

fn parse(bytes: &[u8]) -> Result<Parsed> {
    ensure!(bytes.len()>=84 && bytes.get(4..8)==Some(b"SCCA"),"Firma SCCA inválida");
    let version=u32_at(bytes,0)?;
    let declared=u32_at(bytes,12)? as usize;
    ensure!(declared>=84 && declared<=bytes.len(),"Tamaño PF inconsistente");
    let bytes=&bytes[..declared];
    let metrics_offset=u32_at(bytes,84)? as usize;
    let (first,slots,count)=match (version,metrics_offset) {
        (17,152)=>(120,1,144),
        (23,240)=>(128,1,152),
        (26,304)|(30,304)=>(128,8,208),
        (30,296)|(31,296)=>(128,8,200),
        _=>bail!("Formato PF {version}, estructura de información {metrics_offset} no soportada"),
    };
    ensure!(metrics_offset<=bytes.len(),"Cabecera PF truncada");
    let executable=String::from_utf16_lossy(&utf16(&bytes[16..76]).into_iter().take_while(|v|*v!=0).collect::<Vec<_>>());
    let hash=format!("{:08X}",u32_at(bytes,76)?);
    let run_count=u32_at(bytes,count)?;
    let mut run_times_utc=Vec::new();
    for i in 0..slots { if let Some(t)=filetime(u64_at(bytes,first+i*8)?)? { run_times_utc.push(t); } }
    let start=u32_at(bytes,100)? as usize;
    let size=u32_at(bytes,104)? as usize;
    ensure!(size%2==0,"Área de referencias UTF-16 inválida");
    let mut references=Vec::new();
    if size!=0 {
        ensure!(start>=metrics_offset,"Offset de referencias inválido");
        let end=start.checked_add(size).context("Desbordamiento de referencias")?;
        let strings=utf16(bytes.get(start..end).context("Referencias PF truncadas")?);
        let mut seen=std::collections::HashSet::new();
        for name in strings.split(|v|*v==0).filter(|v|!v.is_empty()) {
            let name=String::from_utf16_lossy(name);
            if seen.insert(name.clone()) { references.push(name); }
        }
    }
    Ok(Parsed{version,executable,hash,run_count,run_times_utc,references})
}

#[cfg(windows)]
fn decompress(bytes: &[u8]) -> Result<Vec<u8>> {
    if !bytes.starts_with(b"MAM") { return Ok(bytes.to_vec()); }
    let flag=*bytes.get(3).context("Cabecera MAM truncada")?;
    ensure!(flag==4||flag==0x84,"Compresión MAM no soportada: {flag:#x}");
    let size=u32_at(bytes,4)? as usize;
    ensure!((84..=MAX_FILE).contains(&size),"Tamaño MAM no permitido");
    let offset=if flag==0x84 {12}else{8};
    let input=bytes.get(offset..).context("Cabecera MAM truncada")?;
    ensure!(!input.is_empty(),"MAM sin datos");
    if flag==0x84 {
        // CRC32 of the complete container with the checksum field zeroed.
        let expected=u32_at(bytes,8)?;
        let mut crc=flate2::Crc::new();
        crc.update(&bytes[..8]); crc.update(&[0;4]); crc.update(input);
        ensure!(crc.sum()==expected,"CRC32 MAM inválido");
    }
    #[link(name="ntdll")]
    unsafe extern "system" {
        fn RtlGetCompressionWorkSpaceSize(format:u16, compress:*mut u32, decompress:*mut u32)->i32;
        fn RtlDecompressBufferEx(format:u16, output:*mut u8, output_len:u32, input:*const u8, input_len:u32, written:*mut u32, workspace:*mut core::ffi::c_void)->i32;
    }
    let (mut compress,mut workspace,mut written)=(0u32,0u32,0u32);
    let status=unsafe{RtlGetCompressionWorkSpaceSize(4,&mut compress,&mut workspace)};
    ensure!(status>=0 && workspace as usize<=MAX_FILE,"No se obtuvo espacio de descompresión: {status:#x}");
    let mut scratch=vec![0u8;workspace as usize];
    let mut output=vec![0u8;size];
    let status=unsafe{RtlDecompressBufferEx(4,output.as_mut_ptr(),size as u32,input.as_ptr(),u32::try_from(input.len())?,&mut written,scratch.as_mut_ptr().cast())};
    ensure!(status>=0 && written as usize==size,"Descompresión MAM fallida: {status:#x}");
    Ok(output)
}
#[cfg(not(windows))]
fn decompress(bytes:&[u8])->Result<Vec<u8>> {
    ensure!(!bytes.starts_with(b"MAM"),"Descompresión MAM requiere Windows");
    Ok(bytes.to_vec())
}

#[derive(serde::Serialize)]
struct Artifact {
    file:String, bytes:u64, modified_utc:Option<String>, parsed:Option<Parsed>, error:Option<String>,
}

pub fn query(args:&[String])->Result<CommandOutput> {
    const USAGE:&str="sys prefetch [NOMBRE] [--detail] [--csv|--json]\n";
    let(mut filter,mut csv,mut json,mut detail)=(None,false,false,false);
    for arg in args {
        match arg.as_str() {
            "-h"|"--help"=>return Ok(CommandOutput::ok(USAGE)),
            "--csv" if !csv&&!json=>csv=true,
            "--json" if !json&&!csv=>json=true,
            "--detail"=>detail=true,
            v if filter.is_none()&&!v.starts_with('-')=>filter=Some(v.to_lowercase()),
            _=>return Ok(CommandOutput::error(USAGE,2)),
        }
    }
    if !cfg!(windows) { return Ok(CommandOutput::error("sys prefetch requiere Windows",1)); }
    let root=std::env::var_os("SystemRoot").map(std::path::PathBuf::from).context("SystemRoot no disponible")?.join("Prefetch");
    let mut rows=Vec::new();
    let mut errors=Vec::new();
    for entry in std::fs::read_dir(&root)? {
        let entry=match entry {Ok(v)=>v,Err(e)=>{errors.push(e.to_string());continue;}};
        let file=entry.file_name().to_string_lossy().into_owned();
        if !file.to_ascii_lowercase().ends_with(".pf")||filter.as_ref().is_some_and(|v|!file.to_lowercase().contains(v)){continue;}
        let kind=match entry.file_type(){Ok(v)=>v,Err(e)=>{errors.push(format!("{file}: {e}"));continue;}};
        if !kind.is_file(){continue;}
        let meta=match entry.metadata(){Ok(v)=>v,Err(e)=>{errors.push(format!("{file}: {e}"));continue;}};
        let read=||->Result<Parsed>{
            use std::io::Read;
            ensure!(meta.len()<=MAX_FILE as u64,"Archivo demasiado grande");
            let mut bytes=Vec::new();
            std::fs::File::open(entry.path())?.take(MAX_FILE as u64+1).read_to_end(&mut bytes)?;
            ensure!(bytes.len()<=MAX_FILE,"Archivo demasiado grande");
            parse(&decompress(&bytes)?)
        };
        let (parsed,error)=match read(){Ok(v)=>(Some(v),None),Err(e)=>{let msg=e.to_string();errors.push(format!("{file}: {msg}"));(None,Some(msg))}};
        rows.push(Artifact{file,bytes:meta.len(),modified_utc:meta.modified().ok().map(|v|chrono::DateTime::<chrono::Utc>::from(v).to_rfc3339()),parsed,error});
    }
    rows.sort_by(|a,b|{
        let time=|r:&Artifact|r.parsed.as_ref().and_then(|p|p.run_times_utc.first()).cloned();
        time(b).cmp(&time(a)).then(a.file.cmp(&b.file))
    });
    let mut out=String::new();
    if json { writeln!(out,"{}",serde_json::to_string_pretty(&serde_json::json!({"source":root,"artifacts":rows,"errors":errors}))?)?; }
    else if csv {
        out.push_str("file,bytes,modified_utc,version,executable,hash,run_count,run_times_utc,references,error\n");
        for r in &rows {
            let p=r.parsed.as_ref();
            let values=[r.file.clone(),r.bytes.to_string(),r.modified_utc.clone().unwrap_or_default(),p.map(|p|p.version.to_string()).unwrap_or_default(),p.map(|p|p.executable.clone()).unwrap_or_default(),p.map(|p|p.hash.clone()).unwrap_or_default(),p.map(|p|p.run_count.to_string()).unwrap_or_default(),p.map(|p|p.run_times_utc.join(" | ")).unwrap_or_default(),p.map(|p|serde_json::to_string(&p.references)).transpose()?.unwrap_or_default(),r.error.clone().unwrap_or_default()];
            writeln!(out,"{}",values.iter().map(|v|crate::support::csv::escape(v)).collect::<Vec<_>>().join(","))?;
        }
    } else {
        writeln!(out,"PREFETCH — EJECUCIONES\nOrigen: {}\nArchivos: {}\nErrores: {}\n",root.display(),rows.len(),errors.len())?;
        let width=rows.iter().map(|r|r.file.chars().count()).max().unwrap_or(7).max(7);
        writeln!(out,"{:<width$}  {:>10}  {:<25}  REFERENCIAS","ARCHIVO","EJECUCIONES","ÚLTIMA EJECUCIÓN UTC")?;
        for r in &rows {
            let p=r.parsed.as_ref();
            writeln!(out,"{:<width$}  {:>10}  {:<25}  {}",r.file,p.map(|p|p.run_count.to_string()).unwrap_or_else(||"—".into()),p.and_then(|p|p.run_times_utc.first()).map(String::as_str).unwrap_or("—"),p.map(|p|p.references.len().to_string()).unwrap_or_else(||"—".into()))?;
            if detail || filter.is_some() {
                if let Some(p)=p {
                    writeln!(out,"Ejecutable: {}\nFormato: {}\nHash: {}\nTiempos UTC: {}",p.executable,p.version,p.hash,p.run_times_utc.join(" | "))?;
                    for reference in &p.references { writeln!(out,"  {}",reference.replace(['\r','\n']," "))?; }
                } else if let Some(error)=&r.error { writeln!(out,"Error: {error}")?; }
            }
        }
    }
    Ok(CommandOutput{stdout:out,stderr:errors.join("\n"),status:if errors.is_empty(){0}else{1}})
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(version:u32,info:u32,run:usize,time:usize)->Vec<u8>{
        let mut b=vec![0;info as usize];
        b[..4].copy_from_slice(&version.to_le_bytes());b[4..8].copy_from_slice(b"SCCA");
        let len=b.len() as u32;b[12..16].copy_from_slice(&len.to_le_bytes());b[84..88].copy_from_slice(&info.to_le_bytes());
        b[run..run+4].copy_from_slice(&7u32.to_le_bytes());b[time..time+8].copy_from_slice(&132_000_000_000_000_000u64.to_le_bytes());
        b
    }
    #[test]
    fn formats_and_run_count_offsets() {
        for (v,s,r,t) in [(17,152,144,120),(23,240,152,128),(26,304,208,128),(30,304,208,128),(30,296,200,128),(31,296,200,128)] {
            let p=parse(&fixture(v,s,r,t)).unwrap();assert_eq!(p.run_count,7);assert_eq!(p.run_times_utc.len(),1);
        }
    }
    #[test]
    fn rejects_bad_signature_and_truncated_metadata(){assert!(parse(&[0;84]).is_err());let mut b=fixture(30,296,200,128);b.truncate(160);assert!(parse(&b).is_err());}
}
