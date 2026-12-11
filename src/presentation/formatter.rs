//! Central SST output formatter. The shell keeps original data; only the
//! presentation boundary chooses the human theme, machine passthrough or
//! terminal-control passthrough. No command owns a visual palette.

#[path = "report_layout.rs"]
mod report_layout;
#[path = "native_layout.rs"]
mod native_layout;
pub(super) use native_layout::{ReportGraphic, report_graphics, semantic_components};

pub const RESET: &str = "\x1b[0m";

// Generate the terminal escape and native renderer color from the same RGB.
macro_rules! tone {
    ($ansi:ident, $rgb:ident, $weight:literal, $r:literal, $g:literal, $b:literal) => {
        pub const $rgb: (u8, u8, u8) = ($r, $g, $b);
        pub const $ansi: &str = concat!("\x1b[", $weight, "38;2;", stringify!($r),
            ";", stringify!($g), ";", stringify!($b), "m");
    };
}
tone!(HEADING, TITLE_RGB, "1;", 250, 189, 47);
tone!(COMMAND, COMMAND_RGB, "1;", 254, 128, 25);
tone!(DETAILS, DETAIL_RGB, "", 235, 219, 178);
tone!(LABEL, LABEL_RGB, "", 131, 165, 152);
tone!(VALUE, DEFAULT_FOREGROUND, "", 184, 187, 38);
tone!(GOOD, SUCCESS_RGB, "1;", 142, 192, 124);
tone!(CAUTION, WARNING_RGB, "1;", 255, 163, 61);
tone!(BAD, FAILURE_RGB, "1;", 251, 73, 52);
tone!(PERFECT, OPTIMAL_RGB, "1;", 131, 165, 205);
const BULLET: &str = LABEL;
pub const DEFAULT_FOREGROUND_HEX: &str = "#B8BB26";
pub const REPORT_HEADER_RGB: (u8,u8,u8) = (63,52,38);
// Separate semantic surfaces identify the reserved display-size value region.
pub const FEATURE_RGB: (u8,u8,u8) = (31,34,32);
pub const FEATURE_ALT_RGB: (u8,u8,u8) = (35,38,35);

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Role { Title, Command, Label, Detail, Value, Success, Warning, Failure, Optimal }
#[derive(Clone,Copy,Debug)]
pub struct TextStyle { pub rgb:(u8,u8,u8),pub scale:f32,pub bold:bool,pub section:bool }
impl Role {
    pub const fn style(self)->TextStyle {
        let (rgb,scale,bold,section)=match self {
            Self::Title=>(TITLE_RGB,1.08,true,true),
            Self::Command=>(COMMAND_RGB,1.0,true,false),
            Self::Label=>(LABEL_RGB,0.90,false,false),
            Self::Detail=>(DETAIL_RGB,0.93,false,false),
            Self::Value=>(DEFAULT_FOREGROUND,1.0,false,false),
            Self::Success=>(SUCCESS_RGB,1.0,true,false),
            Self::Warning=>(WARNING_RGB,1.0,true,false),
            Self::Failure=>(FAILURE_RGB,1.0,true,false),
            Self::Optimal=>(OPTIMAL_RGB,1.0,true,false),
        };
        TextStyle{rgb,scale,bold,section}
    }
    pub const fn ansi(self)->&'static str {
        match self{
            Self::Title=>HEADING,Self::Command=>COMMAND,Self::Label=>LABEL,Self::Detail=>DETAILS,
            Self::Value=>VALUE,Self::Success=>GOOD,Self::Warning=>CAUTION,Self::Failure=>BAD,Self::Optimal=>PERFECT,
        }
    }
    pub fn from_rgb(rgb:(u8,u8,u8))->Option<Self>{
        [Self::Title,Self::Command,Self::Label,Self::Detail,Self::Value,Self::Success,Self::Warning,Self::Failure,Self::Optimal]
            .into_iter().find(|r|r.style().rgb==rgb)
    }
    pub fn paint(self,text:&str)->String{format!("{}{text}{RESET}",self.ansi())}
}
/// Interaction surfaces are shared by the native viewport and VT monitors.
pub const SELECTED_RGB: (u8, u8, u8) = (21, 62, 58);
pub const SURFACE: &str = "\x1b[48;2;29;32;33m";
pub const SURFACE_ALT: &str = "\x1b[48;2;40;40;40m";
pub const SURFACE_HEAD: &str = "\x1b[48;2;60;56;54m";

/// One cycle per 1.6 seconds. A focused caret always remains visible.
pub fn caret_color(step: u8) -> (u8,u8,u8) {
    let level = 8 - (step % 16).abs_diff(8);
    let mix = |a:u8,b:u8| ((u16::from(a)*(8-u16::from(level)) + u16::from(b)*u16::from(level))/8) as u8;
    (mix(COMMAND_RGB.0,TITLE_RGB.0),mix(COMMAND_RGB.1,TITLE_RGB.1),mix(COMMAND_RGB.2,TITLE_RGB.2))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metric { Cpu, Utilization, Loss }
impl Metric {
    pub(super) fn named(label:&str)->Option<Self>{
        match label.trim().to_lowercase().as_str(){
            "cpu"|"cpu%"|"cpu %"|"cpu global"|"uso de cpu"|"cpu uso"|"cpu_usage" => Some(Self::Cpu),
            "ram"|"ram %"|"memory"|"memory %"|"memoria"|"memoria usada"|"uso de memoria"|"disk usage"|"uso de disco"|"memory_usage"|"use%"|"use %"|"uso%"|"uso %" => Some(Self::Utilization),
            "pérdida"|"perdida"|"packet loss"|"pérdida de paquetes" => Some(Self::Loss),
            _ => None,
        }
    }

    pub fn role(self, value:f32, previous:Option<f32>)->Role{
        if !value.is_finite() || value < 0.0 || (self != Self::Cpu && value > 100.0) { return Role::Value; }
        let (warning, critical) = match self {
            Self::Cpu => (25.0,50.0),
            Self::Utilization => (75.0,90.0),
            Self::Loss => (0.1,LOSS_CRITICAL_PERCENT),
        };
        if value >= critical || (self == Self::Cpu && previous.is_some_and(|old|value-old >= 25.0)) { Role::Failure }
        else if value >= warning { Role::Warning } else { Role::Value }
    }
    fn color(self, text:&str, implicit_percent:bool)->Option<&'static str>{
        let value = text.trim();
        let number = value.strip_suffix('%').or_else(|| implicit_percent.then_some(value))?;
        Some(self.role(number.trim().replace(',',".").parse().ok()?,None).ansi())
    }
}

/// Typography uses the same monospace grid for all output. Larger headings
/// and smaller secondary text may vary within the cell bounds, never overlap.
pub fn font_pixels(role:Option<Role>,base:f32,cell_width:f32,cell_height:f32)->f32{
    let scale=role.map_or(1.,|r|r.style().scale);
    (base*scale).min(cell_width/0.60).min(cell_height*0.91).max(1.0)
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum OutputMode { Interactive, Machine, Terminal }
#[derive(Debug,PartialEq,Eq)]
pub struct FormattedOutput { pub stdout:String,pub stderr:String }

/// Remove legacy styling from a human report. A cursor, OSC or other terminal
/// protocol makes the entire input opaque so stripping cannot corrupt it.
fn report_text(text: &str) -> std::borrow::Cow<'_, str> {
    use std::borrow::Cow;
    if !text.contains('\x1b') { return Cow::Borrowed(text); }
    static SGR: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let sgr = SGR.get_or_init(|| regex::Regex::new(r"\x1b\[[0-9;:]*m").unwrap());
    let clean = sgr.replace_all(text, "");
    if clean.contains('\x1b') { Cow::Borrowed(text) } else { clean }
}

/// Normalize native Windows CRLF and CRCRLF only for complete human reports.
/// Bare carriage returns are cursor updates and remain untouched.
fn normalize_report_newlines(text:std::borrow::Cow<'_,str>)->std::borrow::Cow<'_,str>{
    if text.contains(['\x1b','\0','\u{8}'])||!text.contains("\r\n"){return text;}
    static ENDING:std::sync::OnceLock<regex::Regex>=std::sync::OnceLock::new();
    let re=ENDING.get_or_init(||regex::Regex::new(r"\r+\n").expect("line ending pattern"));
    std::borrow::Cow::Owned(re.replace_all(&text,"\n").into_owned())
}

/// ANSI art and ordinary terminal protocols retain their original bytes.
fn metadata_sidecar(text:&str)->String {
    if !text.contains("\x1b[48;2;") || text.contains('\0') {return text.to_owned();}
    let mut output=String::new();
    for line in text.split_inclusive('\n') {
        let (body,ending)=line.strip_suffix('\n').map_or((line,""),|s|(s,"\n"));
        let parts=body.rsplit_once("\x1b[0m  ");
        if let Some((art,side))=parts {
            let plain=report_text(art);
            let value=report_text(side);
            let is_art=art.contains("\x1b[48;2;") && plain.chars().count()>=16
                && plain.chars().all(|c|matches!(c,' '|'█'|'▓'|'▒'|'░'|'%'|'#'|'*'|'+'|'='));
            if is_art && (field_parts(&value).is_some() || value.contains('@')&&!value.contains(char::is_whitespace)) {
                output.push_str(art);output.push_str(RESET);
                if let Some((label,data))=field_parts(&value) {
                    output.push_str(&background(GROUP_FIELDS_RGB));output.push_str("  ");output.push_str(RESET);
                    output.push_str(&Role::Label.paint(label));output.push_str(": ");
                    output.push_str(&Role::Value.paint(data));
                } else {
                    output.push_str("  ");output.push_str(&Role::Title.paint(&value));
                }
                output.push_str(ending);continue;
            }
        }
        output.push_str(line);
    }
    output
}

/// Explicit presentation contract for complete command results. Machine
/// data and terminal protocols go through this same entrypoint unmodified.
pub struct Formatter;
impl Formatter {
    /// Preserve terminal protocols and the original artwork. Only a structured
    /// metadata sidecar beside ANSI character art is eligible for composition.
    pub fn terminal_content(text:&str)->String { metadata_sidecar(text) }
    pub fn mode(command:&str,interactive:bool)->OutputMode{
        if !interactive || is_machine_or_shell_command(command){return OutputMode::Machine;}
        let root=command.split_whitespace().next().unwrap_or("");
        if matches!(root,"fetch"|"neofetch"|"fastfetch"|"keygen"|"helix"|"helix-sst"|"clear"|"reset"){
            return OutputMode::Terminal;
        }
        OutputMode::Interactive
    }
    #[cfg(test)]
    pub fn result(_command:&str,stdout:&str,stderr:&str,cols:u16,_native:&[String],mode:OutputMode)->FormattedOutput{
        Self::present(stdout,stderr,cols,mode)
    }
    /// The production presentation API accepts content, width and transport only.
    pub fn present(stdout:&str,stderr:&str,cols:u16,mode:OutputMode)->FormattedOutput{
        if mode!=OutputMode::Interactive{
            return FormattedOutput{stdout:if mode==OutputMode::Terminal {Self::terminal_content(stdout)}else{stdout.to_owned()},stderr:stderr.to_owned()};
        }
        let width = usize::from(cols.saturating_sub(3)).clamp(18,160);
        let clean = report_text(stdout);
        // Native Windows tools normally emit CRLF. Normalize only line endings,
        // never a standalone carriage return used by an interactive protocol.
        let clean = normalize_report_newlines(clean);
        let kind=classify(&clean);
        let text = compose_text(&clean,cols,kind);
        FormattedOutput {
            stdout:if kind==LayoutKind::Reference{text}else{report_layout::render(&text,width,kind!=LayoutKind::Plain)},
            stderr:report_layout::render(&Self::diagnostic(&normalize_report_newlines(report_text(stderr))),width,true),
        }
    }
    /// Only completed human-readable output can acquire a reading anchor.
    /// Streams, raw screen applications and machine bytes retain VT behavior.
    pub fn readable_result(result:&FormattedOutput,mode:OutputMode)->bool{
        mode==OutputMode::Interactive
            && (!result.stdout.trim().is_empty()||!result.stderr.trim().is_empty())
            && [&result.stdout,&result.stderr].iter().all(|s|{
                let clean=report_text(s);
                !clean.contains(['\x1b','\0','\u{8}']) && !clean.replace("\r\n","\n").contains('\r')
            })
    }
    /// Estimate row advances only when the finite VT history is saturated.
    /// Normally the actual scrollback growth determines the viewport anchor.
    pub fn visual_row_advances(bytes:&[u8],cols:u16)->usize{
        let raw=String::from_utf8_lossy(bytes);
        let clean=report_text(&raw);
        let cols=usize::from(cols.max(1));
        clean.split_inclusive('\n').map(|line|{
            let body=line.trim_end_matches(['\r','\n']);
            display_width(body).saturating_sub(1)/cols+usize::from(line.ends_with('\n'))
        }).sum()
    }
    pub fn diagnostic(text:&str)->String{
        let clean = report_text(text);
        let text = clean.as_ref();
        if text.is_empty()||text.contains('\x1b')||text.contains('\0')||text.contains('\r'){return text.to_owned();}
        let mut out=String::new();
        for line in text.split_inclusive('\n'){
            let body=line.strip_suffix('\n').unwrap_or(line);
            if body.is_empty(){out.push_str(line);continue;}
            // Preserve diagnostic text; only the first label/short line uses
            // the failure role. No extra headings or invented exit status.
            let styled=if let Some((label,value))=body.split_once(": "){
                if label.chars().count()<=40{format!("{}: {value}",Role::Failure.paint(label))}
                else{Role::Failure.paint(body)}
            }else{Role::Failure.paint(body)};
            out.push_str(&styled);if line.ends_with('\n'){out.push('\n');}
        }
        out
    }
    pub fn live(text:&str)->String{style_live_line(&report_text(text))}
    pub fn live_layout(styled:&str,cols:u16)->String {
        if styled.contains(['\r','\0']){return styled.to_owned();}
        let width=usize::from(cols.saturating_sub(3)).clamp(18,160);
        let mut out=String::new();
        for line in styled.split_inclusive('\n') {
            let (body,ending)=line.strip_suffix('\n').map_or((line,""),|s|(s,"\n"));
            out.push_str(body);
            if let Some(strip)=continuity_strip(&report_text(body),width) {
                out.push_str("\r\n");out.push_str(&strip);
            }
            out.push_str(ending);
        }
        out
    }
    pub fn terminal(text:&str)->String{text.to_owned()}
    pub fn stream_bytes(bytes:&[u8],terminal:bool)->Vec<u8>{
        // Binary/partial UTF-8, ANSI protocols and async chunks are passthrough.
        // The complete-line relay opts into semantic styling only after framing.
        if terminal{return bytes.to_vec();}
        std::str::from_utf8(bytes).map_or_else(|_|bytes.to_vec(),|s|Self::live(s).into_bytes())
    }
}

/// Explicit semantic document API for new native reports. The legacy text
/// adapter below remains available during migration; all visual roles and
/// the rendering of both kinds live here, not in command implementations.
#[derive(Default)]
pub struct Document { rows:Vec<(Role,String)> }
impl Document{
    pub fn title(&mut self,text:impl Into<String>){self.line(Role::Title,text); }
    pub fn line(&mut self,role:Role,text:impl Into<String>){self.rows.push((role,text.into()));}
    #[cfg(test)]
    pub fn field(&mut self,name:&str,value:&str){
        self.line(Role::Value,format!("{name}: {value}"));
    }
    pub fn render(&self,mode:OutputMode)->String{
        let mut out=String::new();
        for (role,text) in &self.rows{
            if mode==OutputMode::Interactive{
                if *role==Role::Value{out.push_str(&style_line(text));}
                else{out.push_str(&role.paint(text));}
            }else{out.push_str(text);}
            out.push('\n');
        }
        out
    }
}

fn is_machine_or_shell_command(command: &str) -> bool {
    // Only the human-facing foreground presentation is styled. Pipelines,
    // redirects, scripts and machine-readable modes preserve their bytes.
    command.chars().any(|ch| "|;&><\n\r".contains(ch))
        || command.split_whitespace().any(|part| matches!(
            part, "--json" | "--csv" | "--plain" | "--stdout" | "--xml" | "-j"
        ))
        || command.split_whitespace().collect::<Vec<_>>().windows(2)
            .any(|w|w[0]=="--format"&&matches!(w[1],"xml"|"json"|"csv"|"text"))

}

fn is_table_header(line: &str) -> bool {
    let trimmed = line.trim();
    let columns = trimmed.split_whitespace().collect::<Vec<_>>();
    columns.len() >= 2 && trimmed.len() >= 5
        && columns.iter().all(|column| {
            if matches!(*column,"MiB"|"GiB"|"KiB"|"TiB"|"B/s"|"KB/s"|"MB/s"|"GB/s"|"KiB/s"|"MiB/s"|"GiB/s"|"ms"|"s"|"°C"|"°F"|"%"|"/") { return true; }
            column.chars().any(char::is_alphabetic)
                && !column.chars().any(char::is_lowercase)
        })
        && !trimmed.contains("://")
        && !trimmed.contains(':')
}

fn table_columns(line: &str) -> Vec<(usize, usize)> {
    let bytes = line.as_bytes();
    let mut columns = Vec::new();
    let mut pos = 0;
    while pos < bytes.len() {
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() { pos += 1; }
        if pos >= bytes.len() { break; }
        let start = pos;
        while pos < bytes.len() && !(bytes[pos] == b' ' && bytes.get(pos + 1) == Some(&b' ')) {
            pos += 1;
        }
        let end = pos;
        columns.push((start, end));
    }
    columns
}

#[derive(Default)]
struct TableStyle {
    column_count: usize,
    status: Option<usize>,
    flags: Vec<usize>,
    metrics: Vec<(usize, Metric, bool)>,
}
impl TableStyle {
    fn from_header(line: &str) -> Self {
        let mut style = Self::default();
        let columns=table_columns(line);
        style.column_count=columns.len();
        for (i,(a,b)) in columns.into_iter().enumerate() {
            let label = line[a..b].trim();
            if status_label(label) {
                style.status = Some(i);
            } else if matches!(label.to_lowercase().as_str(),"bloqueada"|"bloqueado"|"locked") {
                style.flags.push(i);
            } else if let Some(metric) = Metric::named(label) {
                style.metrics.push((i,metric,label.contains('%')));
            }
        }
        style
    }
    fn state_column(&self,index:usize)->bool{self.status==Some(index)||self.flags.contains(&index)}
    fn tone(&self, index:usize, value:&str)->Option<&'static str>{
        if self.flags.contains(&index){
            return match value.trim().to_lowercase().as_str(){"sí"|"si"|"yes"|"true"=>Some(BAD),"no"|"false"=>Some(GOOD),"—"|"n/d"=>Some(LABEL),_=>None};
        }
        if self.status==Some(index){
            if status_token(value).is_some_and(|(_,_,tone)|tone==3){Some(LABEL)}else{status_color(value)}
        }else{
            self.metrics.iter().find(|(i,_,_)|*i==index)
                .and_then(|(_,metric,implicit)|metric.color(value,*implicit))
        }
    }
    fn row(&self, line:&str) -> String {
        if self.status.is_none() && self.flags.is_empty() && self.metrics.is_empty() { return style_line(line); }
        let mut out = String::new();
        let mut last = 0;
        let columns=table_columns(line);
        if columns.len()!=self.column_count { return line.to_owned(); }
        for (i,(a,b)) in columns.into_iter().enumerate() {
            let value = &line[a..b];
            let tone = self.tone(i,value);
            if let Some(color) = tone {
                out.push_str(&line[last..a]);
                if self.state_column(i){
                    out.push_str(&paint_state_cell(value,color));
                }else{
                    out.push_str(color);
                    out.push_str(value);
                    out.push_str(RESET);
                }
                last = b;
            }
        }
        out.push_str(&line[last..]);
        out
    }
}

#[derive(Default)]
pub struct LiveReport { table: TableStyle, header: Option<String> }
impl LiveReport {
    pub fn line(&mut self, line:&str)->String {
        let text = report_text(line);
        if text.contains(['\r','\0','\x1b']) { return text.into_owned(); }
        let columns=table_columns(&text).len();
        // A numeric PID and an uppercase state are a data row, not a title.
        // Preserve the live schema until a real boundary or a repeated header.
        if let Some(header)=&self.header {
            if !text.trim().is_empty() && !is_table_header(&text)
                && field_parts(&text).is_none() && columns==table_columns(header).len() {
                return self.table.row(&text);
            }
        }
        if is_table_header(&text) && columns>=2 {
            self.table=TableStyle::from_header(&text);
            self.header=Some(text.to_string());
            return Role::Title.paint(&text);
        }
        self.header=None;
        self.table=TableStyle::default();
        stream_line(&text)
    }
}

/// Classify only the *output*. Invocation and registry information are not
/// permitted here. They are relevant only to machine/VT transport routing.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum LayoutKind { Plain, Reference, Assessment, Summary, Report }
fn classify(text:&str)->LayoutKind{
    if text.trim().is_empty()||text.contains(['\x1b','\0','\r','\u{8}']){return LayoutKind::Plain;}
    if help_document(text){return LayoutKind::Reference;}
    if text.lines().any(|l|matches!(l.trim().to_uppercase().as_str(),"CONCLUSIÓN"|"CONCLUSION"))
        && text.lines().any(|l|numbered_section(l).is_some()){return LayoutKind::Assessment;}
    if text.lines().any(|l|l.starts_with("Conteo: "))
        && text.lines().any(is_status_field){return LayoutKind::Summary;}
    if text.lines().any(|l|is_section_heading(l)||is_status_field(l)||looks_like_tabular_header(l)
        ||is_table_header(l)||field_parts(l).is_some()||report_layout::underline(l)){
        LayoutKind::Report
    }else{LayoutKind::Plain}
}
fn numbered_section(line:&str)->Option<&str>{
    let (number,title)=line.trim().split_once(". ")?;
    (number.chars().next().is_some_and(|c|c.is_ascii_digit())
        && number.chars().all(|c|c.is_ascii_alphanumeric())).then_some(title)
}

fn status_label(label:&str)->bool{
    let key=label.trim().to_lowercase();
    matches!(key.as_str(),"estado"|"status"|"state"|"salud"|"health"|"resultado"|"result"|
        "nivel"|"level"|"severidad"|"severity"|"admin"|"administrativo"|"operativo"|"operational"|"enlace físico"|"enlace fisico"|
        "link state"|"conectado"|"connected"|"autorización efectiva"|"autenticación")
        ||key.starts_with("estado ")||key.starts_with("status ")
}
fn is_status_field(line:&str)->bool{
    line.trim().split_once(": ").is_some_and(|(key,_)|status_label(key))
}

fn looks_like_tabular_header(line: &str) -> bool {
    let text = line.trim();
    text.len() > 7 && text.split_whitespace().count() >= 3
        && text.chars().any(|c| c.is_ascii_uppercase())
        && !text.chars().any(|c| c.is_ascii_lowercase())
        && !text.contains("://")
}

pub(super) fn status_color(value: &str) -> Option<&'static str> {
    // Never infer a status from incidental words in help descriptions,
    // hostnames, commands, process names or arbitrary prose.
    let value = value.trim().trim_end_matches(['.', ';']);
    if value.len() > 55 || value.split_whitespace().count() > 5 {
        return None;
    }
    let normalized = value.to_uppercase();
    let status = normalized.as_str();
    if matches!(status,"DESHABILITADA"|"DESHABILITADO"|"DISABLED"|"LOCAL"|"ESCANEANDO"|"EN ESPERA"){return Some(LABEL);}
    if status.starts_with("FALLO ")&&status.contains('/') {return Some(CAUTION);}
    if ["CRÍTICO", "CRITICO", "ERROR", "FALLO", "FAILED",
        "DENEGADO", "DESCONECTADO", "SIN ENLACE",
        "NO DISPONIBLE", "DETENIDO", "DESHABILITADO", "SIN CONEXIÓN", "ALERTA",
        "INACTIVO", "BLOQUEADO", "DOWN", "OFFLINE"]
        .iter().any(|term| status == *term || status.starts_with(&format!("{term} ")))
    {
        Some(BAD)
    } else if ["ADVERTENCIA", "ATENCIÓN", "ATENCION",
        "PENDIENTE", "DEGRADADO", "INDETERMINADO",
        "SIN IP", "DESCONOCIDO", "WARNING", "REQUIERE REVISIÓN", "NO VERIFICADA",
        "SIN PERFIL DOT3 CONFIRMADO", "SIN GATEWAY POR DEFECTO", "SIN DIRECCIONES", "ICMP NO RESPONDE", "NO RESPONDE", "SOSPECHA", "REVISAR", "RECURSOS"]
        .iter().any(|term| status == *term || status.starts_with(&format!("{term} ")))
    {
        Some(CAUTION)
    } else if ["PERFECTO", "PERFECTA", "ÓPTIMO", "OPTIMO",
        "ÓPTIMA", "OPTIMA", "EXCELENTE"]
        .contains(&status)
    {
        Some(PERFECT)
    } else if ["ESTABLISHED", "LISTENING", "CONECTADO", "CONECTADA", "CORRECTO",
        "CORRECTA", "ACTIVO", "ACTIVA", "OPERATIVO",
        "OPERATIVA", "DISPONIBLE", "HABILITADA", "HABILITADO", "ENABLED", "OK", "UP", "ENLACE DETECTADO", "ENLACE ACTIVO", "PRESENTE",
        "EJECUTÁNDOSE", "EJECUTANDOSE", "EN EJECUCIÓN", "RUNNING",
        "ICMP RESPONDE", "RESPONDE", "RESUELTO", "CONECTIVIDAD TCP CONFIRMADA", "CUENTA DESBLOQUEADA", "CUENTA SIN BLOQUEO PENDIENTE"]
        .contains(&status)
    {
        Some(GOOD)
    } else { None }
}

/// Recognize actual structural sections in a native SST report. We do not
/// infer "a section" from every sentence containing a colon.
fn is_section_heading(line: &str) -> bool {
    let text = line.trim();
    if text.is_empty() || text.chars().count() > 72 { return false; }
    if text.ends_with(':') && !text.contains("://") {
        let name = text.trim_end_matches(':').trim().to_ascii_lowercase();
        // A status key without a value is NOT a decorative section.
        if matches!(name.as_str(),
            "estado" | "status" | "salud" | "resultado" |
            "ip" | "mac" | "nombre" | "puerto" | "servidor" |
            "error" | "aviso" | "advertencia" | "latencia")
        { return false; }
        return text.chars().any(char::is_alphabetic)
            && text.chars().filter(|ch| *ch == ':').count() == 1;
    }
    if text.starts_with("== ") { return true; }
    // Numbered records are local section headings, not raw pink prose.
    if let Some((number,name))=text.strip_prefix('[').and_then(|s|s.split_once("] ")) {
        if !number.is_empty() && number.chars().all(|c|c.is_ascii_digit())
            && name.chars().any(char::is_alphabetic) {return true;}
    }
    if let Some((number, title)) = text.split_once(". ") {
        if number.chars().next().is_some_and(|c|c.is_ascii_digit())
            && number.chars().all(|c|c.is_ascii_alphanumeric())
            && title.chars().any(char::is_alphabetic) { return true; }
    }
    !text.contains(':') && text.chars().any(char::is_alphabetic)
        && !text.chars().any(char::is_lowercase)
}

fn field_label_tone(label:&str)->&'static str{
    match label.trim().to_lowercase().as_str(){
        "error"|"error crítico"|"error critico"|"fallo"|"crítico"|"critico"=>BAD,
        "advertencia"|"aviso"|"warning"|"atención"|"atencion"=>CAUTION,
        _=>LABEL,
    }
}
fn field_value_tone(label:&str,value:&str)->&'static str{
    if field_label_tone(label)!=LABEL{return DETAILS;}
    if status_label(label){
        if matches!(value.trim().to_uppercase().as_str(),"N/D"|"SIN DATOS"|"NO HAY DATOS"){return LABEL;}
        if let Some(tone)=status_color(value){return tone;}
    }
    if let Some((metric,n))=bounded_metric(label,value){return metric.role(n,None).ansi();}
    let key=label.trim().to_lowercase();
    if let Some(tone)=Metric::named(&key).and_then(|metric|metric.color(value,key.contains('%'))){return tone;}
    if display_width(value)>40||matches!(key.as_str(),"diagnóstico"|"diagnostico"|"nota"|"evidencia"|"evidencia detallada"|"motivo"|"fuente"|"fuentes consultadas"|"descripción"|"descripcion"){DETAILS}else{VALUE}
}
/// Status geometry is authorized by the field/column schema, not by a
/// word in prose, a process name, or the foreground colour of a metric.
pub(super) fn status_token(value:&str)->Option<(u8,u8,u8)>{
    let tone=match status_color(value){
        Some(GOOD)=>0,Some(CAUTION)=>1,Some(BAD)=>2,
        _ if matches!(value.trim().to_uppercase().as_str(),"SIN DATOS"|"NO HAY DATOS"|"N/D")=>3,
        _=>return None,
    };
    Some((18,226,tone))
}
pub(super) fn decode_status_token(rgb:(u8,u8,u8))->Option<i32>{
    (rgb.0==18&&rgb.1==226&&rgb.2<=3).then_some(i32::from(rgb.2))
}
fn paint_state_cell(value:&str,tone:&str)->String {
    let marker=match tone{GOOD=>Some((18,226,0)),CAUTION=>Some((18,226,1)),BAD=>Some((18,226,2)),
        LABEL if matches!(value.trim().to_uppercase().as_str(),"N/D"|"SIN DATOS"|"NO HAY DATOS"|"—")=>Some((18,226,3)),_=>None};
    if let Some(marker)=marker{format!("{}{tone}{value}{RESET}",background(marker))}
    else{format!("{tone}{value}{RESET}")}
}
fn paint_status(value:&str,tone:&str)->String {
    if let Some(marker)=status_token(value){
        format!("{}{tone}{value}{RESET}",background(marker))
    }else{
        format!("{tone}{value}{RESET}")
    }
}

fn paint_field_value(label:&str,value:&str,fragment:&str,first:bool)->String{
    // A qualified link/service state is not proof of a different condition.
    // Preserve its qualification and distinguish it from the measured state.
    if first&&status_label(label) {
        if let Some((state,_))=value.split_once(" (") {
            if let Some(tone)=status_color(state){
                if let Some(suffix)=fragment.strip_prefix(state){
                    return format!("{}{DETAILS}{suffix}{RESET}",paint_status(state,tone));
                }
            }
        }
    }
    let tone=field_value_tone(label,value);
    if first&&fragment==value&&status_label(label) {
        return paint_status(fragment,tone);
    }
    format!("{tone}{fragment}{RESET}")
}

/// Generic measured scalar record: label, explicit quantity and its source.
/// No scale or thermal/latency limit is invented when none was supplied.
fn scalar_record(line:&str)->Option<(&str,&str,&str)>{
    let columns=table_columns(line);
    if columns.len()!=3{return None;}
    let part=|i:usize|line[columns[i].0..columns[i].1].trim();
    let (label,value,source)=(part(0),part(1),part(2));
    let (number,unit)=value.rsplit_once(' ')?;
    let number=number.replace(',',".").parse::<f64>().ok()?;
    if !number.is_finite()||label.is_empty()||!source.starts_with('[')||!source.ends_with(']'){
        return None;
    }
    if !matches!(unit,"°C"|"°F"|"ms"|"s"|"Mbps"|"Gbps"|"KiB"|"MiB"|"GiB"|"MB/s"|"MiB/s"|"V"|"W"|"RPM"){
        return None;
    }
    Some((label,value,source))
}
fn style_line(line: &str) -> String {
    if line.trim().is_empty() { return line.to_owned(); }
    let stripped = line.trim_start();
    if let Some(rest)=stripped.strip_prefix('[') {
        if let Some((severity,detail))=rest.split_once("] ") {
            let tone=match severity {"CRÍTICO"=>Some(BAD),"SOSPECHOSO"|"REVISAR"=>Some(CAUTION),"OBSERVAR"=>Some(LABEL),_=>None};
            if let Some(tone)=tone{return format!("{tone}● {severity}{RESET}  {VALUE}{detail}{RESET}");}
        }
    }
    if is_section_heading(stripped) {
        return format!("{HEADING}{stripped}{RESET}");
    }
    if let Some((field, value)) = stripped.split_once(": ") {
        // Semantic labels and values. Do not treat a command description as a
        // status, even if it happens to contain "conectados" or "disponible".
        if !field.is_empty() && field.chars().count() <= 40
           && !field.contains("  ") && field.chars().any(char::is_alphabetic)
        {
            let indent = &line[..line.len() - stripped.len()];
            let label_color=field_label_tone(field);
            let styled=paint_field_value(field,value,value,true);
            return format!("{indent}{label_color}{field}:{RESET} {styled}");
        }
    }
    if stripped.starts_with('•') {
        let indent = &line[..line.len() - stripped.len()];
        return format!("{indent}{BULLET}•{RESET} {}", stripped.trim_start_matches('•').trim_start());
    }
    // Explanatory prose is subordinate to actual values. Never infer a
    // status from an arbitrary word in the transcript.
    Role::Detail.paint(line)
}

/// Shared presentation for incremental external-process output. Each complete
/// line is formatted in place; no extra titles or blank lines get inserted.
/// Data streams are untouched because only direct interactive GUI output uses
/// this path. Existing ANSI, CR progress bars and NUL bytes are preserved.
pub fn style_live_line(line: &str) -> String {
    if line.contains('\x1b') || line.contains('\r') || line.contains('\0') {
        return line.to_owned();
    }
    if line.contains('\n') {
        line.split_inclusive('\n').map(|part| {
            let body=part.strip_suffix('\n').unwrap_or(part);
            let mut styled=stream_line(body);
            if part.ends_with('\n'){styled.push('\n');}
            styled
        }).collect()
    } else { stream_line(line) }
}

fn stream_line(line:&str)->String{
    if line.trim().is_empty(){return line.to_owned();}
    if is_section_heading(line){return Role::Title.paint(line);}
    // A stream is a running transcript, not a sequence of report headers.
    style_line(line)
}

/// Display completion alternatives on a measured grid, without editing
/// the input or interpreting file-name control characters as terminal commands.
pub fn completion_catalogue(matches:&[String],cols:u16)->String {
    let width=usize::from(cols.saturating_sub(3)).max(8);
    let items:Vec<String>=matches.iter().map(|s|s.chars().map(|c|if c.is_control(){'�'}else{c}).collect()).collect();
    let cell=items.iter().map(|s|display_width(s)).max().unwrap_or(1).saturating_add(3);
    let columns=(width/cell.max(1)).clamp(1,4);
    let mut out=format!("\r\n{}\r\n",Role::Title.paint("SUGERENCIAS"));
    for row in items.chunks(columns) {
        if columns==1 {
            for item in row {
                for part in wrap_line(item,width) {
                    out.push_str(&Role::Command.paint(&part));out.push_str("\r\n");
                }
            }
        } else {
            for (i,item) in row.iter().enumerate() {
                if i>0 {out.push_str("  ");}
                out.push_str(&Role::Command.paint(item));
                if i+1<row.len(){out.push_str(&" ".repeat(cell.saturating_sub(2+display_width(item))));}
            }
            out.push_str("\r\n");
        }
    }
    out
}
#[cfg(test)]
mod completion_catalogue_tests {
    use super::*;
    #[test]
    fn candidates_remain_readable_and_control_bytes_do_not_escape(){
        let items=vec!["interfaces".into(),"profiles".into(),"networks".into(),"unsafe\x1bname".into()];
        for cols in [20,80,120] {
            let out=completion_catalogue(&items,cols);
            let clean=report_text(&out);
            assert!(clean.contains("interfaces")&&clean.contains("profiles")&&clean.contains("networks"));
            assert!(!clean.contains('\x1b'));
            assert!(clean.lines().all(|line|display_width(line.trim_end_matches('\r'))<=usize::from(cols)));
        }
    }
}

fn display_width(s: &str) -> usize {
    // SST's embedded terminal primarily uses monospace Latin text and box
    // drawing. Estimate display columns to prevent viewport overflow.
    s.chars().map(|c| if c.is_ascii() || ('\u{2500}'..='\u{257f}').contains(&c) {
        1
    } else if ('\u{1100}'..='\u{115f}').contains(&c)
        || ('\u{2e80}'..='\u{a4cf}').contains(&c)
        || ('\u{ac00}'..='\u{d7a3}').contains(&c)
        || ('\u{f900}'..='\u{faff}').contains(&c)
        || ('\u{fe10}'..='\u{fe6f}').contains(&c)
        || ('\u{ff00}'..='\u{ff60}').contains(&c)
    { 2 } else { 1 }).sum()
}

/// Soft-wrap at word boundaries before passing text to vt100. Keeping complete
/// fragments with their own indentation prevents one long release note from
/// destroying the surrounding report structure.
fn wrap_line(line: &str, width: usize) -> Vec<String> {
    if display_width(line) <= width { return vec![line.to_owned()]; }
    let leading = line.chars().take_while(|c| c.is_whitespace()).count().min(8);
    let trimmed = line.trim();
    let (first_indent, continuation) = if let Some(text) = trimmed.strip_prefix("+ ") {
        let _ = text;
        ("  • ".to_owned(), "    ".to_owned())
    } else if let Some(text) = trimmed.strip_prefix("• ") {
        let _ = text;
        ("  • ".to_owned(), "    ".to_owned())
    } else {
        (" ".repeat(leading), " ".repeat((leading + 2).min(10)))
    };
    let text = trimmed.strip_prefix("+ ").or_else(|| trimmed.strip_prefix("• ")).unwrap_or(trimmed);
    let available = width.max(12);
    let mut lines = Vec::new();
    let mut current = first_indent;
    for word in text.split_whitespace() {
        // A single long URL or hash also needs a bounded fallback; do not drop
        // or truncate any content.
        let mut word_chunk = String::new();
        for ch in word.chars() {
            let next = display_width(&word_chunk) + display_width(&ch.to_string());
            if next + display_width(&continuation) > available && !word_chunk.is_empty() {
                if !current.trim().is_empty() {
                    if display_width(&current) + display_width(&word_chunk) + 1 <= available {
                        if !current.ends_with(' ') { current.push(' '); }
                        current.push_str(&word_chunk);
                    } else {
                        lines.push(current);
                        current = format!("{continuation}{word_chunk}");
                    }
                } else {
                    current.push_str(&word_chunk);
                }
                if display_width(&current) >= available {
                    lines.push(current);
                    current = continuation.clone();
                }
                word_chunk.clear();
            }
            word_chunk.push(ch);
        }
        if word_chunk.is_empty() { continue; }
        let separator = if current.trim().is_empty() || current.ends_with(' ') { 0 } else { 1 };
        if display_width(&current) + separator + display_width(&word_chunk) > available
            && !current.trim().is_empty()
        {
            lines.push(current);
            current = continuation.clone();
        }
        if !current.ends_with(' ') && !current.trim().is_empty() { current.push(' '); }
        current.push_str(&word_chunk);
    }
    if !current.trim().is_empty() { lines.push(current); }
    lines
}

/// Reorder the network assessment only for the interactive display. Raw output,
/// CSV, scripts and redirects retain the original evidence and layout.

// Reusable report components. Layout is computed in visible cells before
// styling, so both native and console frontends receive identical content.
const TABLE_BAND: &str = "\x1b[48;2;36;39;38m";
const TABLE_HEADER: &str = "\x1b[48;2;56;54;46m";
const METER_TRACK: &str = "\x1b[48;2;60;56;55m";
pub const METER_OK_RGB:(u8,u8,u8)=(103,145,85);
pub const METER_WARN_RGB:(u8,u8,u8)=(184,108,35);
pub const METER_BAD_RGB:(u8,u8,u8)=(179,57,43);

fn background(rgb:(u8,u8,u8))->String{
    format!("\x1b[48;2;{};{};{}m",rgb.0,rgb.1,rgb.2)
}
fn preserve_band(text:&str,band:&str)->String {
    // Existing semantic foreground spans must not reset the row background.
    let mut out=String::from(band);
    out.push_str(&text.replace(RESET,&format!("{RESET}{band}")));
    out.push_str(RESET);
    out
}
fn field_parts(line:&str)->Option<(&str,&str)>{
    let (name,value)=line.trim_start().split_once(": ")?;
    if name.is_empty()||name.chars().count()>40||name.contains("  ")
        || !name.chars().any(char::is_alphabetic){return None;}
    Some((name,value))
}
pub(super) fn percent_metric(name:&str,value:&str)->Option<(Metric,f32)>{
    let metric=Metric::named(name)?;
    let value=value.trim();
    let raw=value.strip_suffix('%').or_else(||name.contains('%').then_some(value))?;
    let amount=raw.trim().replace(',',".").parse::<f32>().ok()?;
    if !amount.is_finite()||!(0.0..=100.0).contains(&amount){return None;}
    Some((metric,amount))
}
fn meter(metric:Metric,value:f32,width:usize)->String{
    let filled=(width as f32*value/100.0).round() as usize;
    let rgb=match metric.role(value,None){
        Role::Failure=>METER_BAD_RGB,Role::Warning=>METER_WARN_RGB,_=>METER_OK_RGB,
    };
    format!("{}{}{RESET}{METER_TRACK}{}{RESET}",background(rgb),
        " ".repeat(filled)," ".repeat(width-filled))
}
fn render_field_group(lines:&[&str],width:usize)->String {
    let mut out=Vec::new();
    let metrics=lines.iter().filter_map(|line|{
        let (name,value)=field_parts(line)?;
        bounded_metric(name,value).map(|(metric,n)|(name,value,metric,n))
    }).collect::<Vec<_>>();
    // Display real measurements as a dedicated region when the group is small;
    // long inventories retain compact tables/fields.
    if !metrics.is_empty() && metrics.len()<=3 && lines.len()<=10 {
        if let Some(cards)=report_layout::metric_grid(&metrics,width){
            out.extend(cards);
            let rest=lines.iter().copied().filter(|line|field_parts(line).is_none_or(|(name,value)|bounded_metric(name,value).is_none())).collect::<Vec<_>>();
            if !rest.is_empty(){out.extend(ordinary_fields(&rest,width));}
            return out.join("\n")+"\n";
        }
    }
    ordinary_fields(lines,width).join("\n")+"\n"
}
/// Explicit report context and evidence references use shared presentation
/// roles. These are labels of existing data, not inferred actions or results.
pub(super) const METADATA_TAB_RGB:(u8,u8,u8)=(18,225,1);
pub(super) const EVIDENCE_REF_RGB:(u8,u8,u8)=(18,225,2);
fn context_field(line:&str)->Option<(&str,&str,(u8,u8,u8))>{
    let (label,value)=field_parts(line)?;
    if value.trim().is_empty(){return None;}
    let marker=match label.trim().to_lowercase().as_str(){
        "origen"|"fuente"|"fuentes consultadas"|"ámbito"|"ambito"|"source"|"scope"=>METADATA_TAB_RGB,
        "evidencia detallada"|"archivo de evidencia"|"evidence file"=>EVIDENCE_REF_RGB,
        _=>return None,
    };
    Some((label,value,marker))
}
fn ordinary_fields(lines:&[&str],width:usize)->Vec<String>{
    let styles:Vec<_>=lines.iter().map(|s|style_line(s)).collect();
    let styles:Vec<_>=styles.iter().map(String::as_str).collect();
    let mut out=Vec::new();
    let grouped=lines.len()>=3 && width>=24;
    let inner=width.saturating_sub(if grouped{3}else{0});
    // Keep short explicit context fields in their own labelled strip.
    // Other properties retain the normal grid and the original reading order.
    if lines.iter().any(|line|context_field(line).is_some()) {
        let mut first=0;
        for (i,line) in lines.iter().enumerate(){
            if let Some((label,value,marker))=context_field(line){
                if i>first {
                    report_layout::fields(&lines[first..i],&styles[first..i],inner,&mut out);
                }
                out.extend(report_layout::context_row(label,value,marker,inner));
                first=i+1;
            }
        }
        if first<lines.len(){
            report_layout::fields(&lines[first..],&styles[first..],inner,&mut out);
        }
    } else if !report_layout::field_grid(lines,inner,&mut out){
        report_layout::fields(lines,&styles,inner,&mut out);
    }
    if grouped {
        let gutter=format!("{}  {RESET} ",background(GROUP_FIELDS_RGB));
        for row in &mut out {*row=format!("{gutter}{row}");}
    }
    out
}
fn table_header_band(line:&str,width:usize)->String {
    let padded=format!("{HEADING}{line}{}"," ".repeat(width.saturating_sub(display_width(line))));
    preserve_band(&padded,TABLE_HEADER)
}
fn table_body_band(line:&str,styled:&str,width:usize,index:usize)->String{
    if index%2==0 {
        let padded=format!("{styled}{}"," ".repeat(width.saturating_sub(display_width(line))));
        preserve_band(&padded,TABLE_BAND)
    } else { styled.to_owned() }
}

fn compose_assessment(stdout:&str,width:usize)->Option<String>{
    let mut source=stdout.lines().map(str::trim).filter(|l|!l.is_empty());
    let title=source.next()?;
    let mut blocks:Vec<(String,Vec<String>)>=Vec::new();
    let mut meta=Vec::new();
    let mut trailing=Vec::new();
    for line in source{
        if line.starts_with("Evidencia detallada: "){trailing.push(line);continue;}
        if matches!(line.to_uppercase().as_str(),"CONCLUSIÓN"|"CONCLUSION") {
            blocks.push((line.to_owned(),Vec::new()));
        }else if let Some(name)=numbered_section(line){
            blocks.push((name.to_owned(),Vec::new()));
        }else if let Some((_,rows))=blocks.last_mut(){rows.push(line.to_owned());}
        else{meta.push(line.to_owned());}
    }
    let index=blocks.iter().position(|(n,_)|matches!(n.to_uppercase().as_str(),"CONCLUSIÓN"|"CONCLUSION"))?;
    let (caption,summary)=blocks.remove(index);
    let mut doc=Document::default();doc.title(title);
    let mut out=doc.render(OutputMode::Interactive);
    let emit=|out:&mut String,line:&str|{
        if let Some((label,value,marker))=context_field(line) {
            for part in report_layout::context_row(label,value,marker,width) {
                out.push_str(&part);out.push('\n');
            }
        } else {
            for part in wrap_line(line,width){out.push_str(&style_line(&part));out.push('\n');}
        }
    };
    out.push('\n');
    for line in summary{
        if is_status_field(&line){
            if let Some((_,status))=line.split_once(": "){
                out.push_str(&report_layout::feature_grid(&[(&caption,status,status_color(status).unwrap_or(VALUE))],width));
                continue;
            }
        }
        emit(&mut out,&line);
    }
    if !meta.is_empty(){out.push('\n');}
    for line in &meta {emit(&mut out,line);}
    out.push_str(&format!("\n{HEADING}Comprobaciones{RESET}\n"));
    let label_width=blocks.iter().map(|(n,_)|display_width(n)).max().unwrap_or(0).min(width/2);
    for (name,rows) in blocks{
        let status=rows.iter().find(|s|is_status_field(s)).and_then(|s|s.split_once(": ").map(|(_,v)|v));
        if let Some(status)=status{
            let gap=label_width.saturating_sub(display_width(&name))+3;
            let color=status_color(status).unwrap_or(VALUE);
            if display_width(&name)+gap+display_width(status)<=width{
                out.push_str(&format!("{LABEL}{name}{RESET}{}{}\n"," ".repeat(gap),paint_status(status,color)));
            }else{emit(&mut out,&name);emit(&mut out,&format!("  Estado: {status}"));}
        }else{emit(&mut out,&name);}
        let mut removed_status=false;
        for row in rows{
            if !removed_status&&is_status_field(&row){removed_status=true;continue;}
            emit(&mut out,&format!("    {row}"));
        }
    }
    if !trailing.is_empty(){out.push('\n');for line in trailing{emit(&mut out,line);}}
    Some(out)
}

/// Called only for a direct, interactive GUI command. Uses the actual terminal
/// width, including resized windows. Raw Bash redirections and pipes stay
/// completely byte-for-byte intact.
pub fn decorate_at_width(command: &str, stdout: &str, cols: u16) -> String {
    decorate_with_native_commands(command, stdout, cols, None)
}

/// Shared human-facing report renderer for every SST-owned built-in command,
/// including aliases added to the registry. Only machine output and external
/// commands remain byte-for-byte untouched.
#[allow(dead_code)] // legacy adapter; production uses Formatter::present
pub fn decorate_registered_at_width(
    command: &str,
    stdout: &str,
    cols: u16,
    registered_native: &[String],
) -> String {
    decorate_with_native_commands(command, stdout, cols, Some(registered_native))
}


fn help_document(stdout:&str)->bool{
    if stdout.lines().take(10).any(|line|{
        let lower=line.trim_start().to_ascii_lowercase();
        lower.starts_with("uso:")||lower.starts_with("usage:")
    }){return true;}
    // A syntax/description pair under a heading can identify a reference
    // even without a usage line. A tabular header rules out that inference.
    let lines:Vec<_>=stdout.lines().collect();
    if lines.iter().any(|l|is_table_header(l)&&table_columns(l).len()>=2){return false;}
    let pairs=lines.iter().filter_map(|l|help_pair(l)).collect::<Vec<_>>();
    let shared= pairs.first().and_then(|(syntax,_)|syntax.split_whitespace().next()).is_some_and(|root|
        pairs.len()>=2&&pairs.iter().all(|(syntax,_)|syntax.split_whitespace().next()==Some(root)));
    let heading=lines.first().is_some_and(|l|is_section_heading(l)||l.contains(" — ")||l.contains(" – "));
    heading&&(shared||pairs.iter().any(|(syntax,_)|syntax.contains(" --")||syntax.contains('[')))
}
fn help_pair(line:&str)->Option<(&str,&str)>{
    let line=line.trim();
    let i=line.find("  ")?;
    let syntax=line[..i].trim();
    let description=line[i..].trim();
    if syntax.is_empty()||description.is_empty()||display_width(syntax)>65||syntax.ends_with(':'){return None;}
    Some((syntax,description))
}
/// Help is an indexed reference, not an inventory or a diagnosis. The
/// descriptions of an entire document share one left edge.
fn compact_help(stdout:&str,width:usize)->String{
    let root=stdout.lines().find_map(|line|help_pair(line).and_then(|(syntax,_)|syntax.split_whitespace().next())).unwrap_or("");
    let label_width=stdout.lines().filter_map(help_pair).map(|(k,_)|display_width(k))
        .max().unwrap_or(0).min(width.saturating_sub(22)).min(40);
    let mut result=Vec::new();
    let mut first_content=true;
    for line in stdout.lines(){
        let trimmed=line.trim();
        if trimmed.is_empty(){
            if result.last().is_some_and(|l:&String|!l.is_empty()){result.push(String::new());}
        }else if first_content && (trimmed.contains(" — ") || trimmed.contains(" – "))
            && display_width(trimmed)<=width {
            result.extend(report_layout::headline(trimmed,width));
        }else if let Some((key,value))=trimmed.split_once(": ")
            && matches!(key.to_ascii_lowercase().as_str(),"uso"|"usage"|"ejemplo"|"example"|"ejemplos"|"examples")
        {
            result.push(Role::Label.paint(&format!("{key}:")));
            for part in reference_lines(value,width.saturating_sub(2)){result.push(format!("  {}",Role::Command.paint(&part)));}
        }else if is_section_heading(trimmed){
            result.push(Role::Title.paint(trimmed));
        }else if let Some((syntax,description))=help_pair(line){
            let indent=label_width+4;
            if display_width(syntax)>label_width||width<36{
                for part in reference_lines(syntax,width.saturating_sub(2)){result.push(format!("  {}",Role::Command.paint(&part)));}
                for part in wrap_line(description,width.saturating_sub(4)){result.push(format!("    {}",Role::Detail.paint(&part)));}
            }else{
                for (i,part) in wrap_line(description,width.saturating_sub(indent)).iter().enumerate(){
                    if i==0{
                        result.push(format!("  {COMMAND}{syntax}{RESET}{}{DETAILS}{part}{RESET}"," ".repeat(indent-2-display_width(syntax))));
                    }else{result.push(format!("{}{DETAILS}{part}{RESET}"," ".repeat(indent)));}
                }
            }
        }else if !root.is_empty()&&trimmed.starts_with(&format!("{root} "))&&!trimmed.contains(" — "){
            for part in reference_lines(trimmed,width.saturating_sub(2)){result.push(format!("  {}",Role::Command.paint(&part)));}
        }else{
            for part in wrap_line(trimmed,width){result.push(Role::Detail.paint(&part));}
        }
        if !trimmed.is_empty(){first_content=false;}
    }
    while result.last().is_some_and(String::is_empty){result.pop();}
    if result.is_empty(){String::new()}else{result.join("\n")+"\n"}
}


fn decorate_with_native_commands(
    command: &str, stdout: &str, cols: u16,
    _registered_native: Option<&[String]>,
) -> String {
    if Formatter::mode(command,true)!=OutputMode::Interactive || stdout.contains(['\x1b','\0']) {return stdout.to_owned();}
    compose_text(stdout,cols,classify(stdout))
}

fn compose_text(stdout:&str,cols:u16,kind:LayoutKind)->String{
    if kind==LayoutKind::Plain{return stdout.to_owned();}
    // Leave a small right margin so the cursor never autowraps a full row.
    let width = (cols as usize).saturating_sub(3).clamp(18, 160);
    match kind {
        LayoutKind::Reference=>return compact_help(stdout,width),
        LayoutKind::Assessment=>if let Some(summary)=compose_assessment(stdout,width){return summary;},
        LayoutKind::Summary=>if let Some(summary)=report_layout::counted_summary(stdout,width){return summary;},
        _=>{}
    }
    let mut result=String::new();
    // The prompt already shows the command. Do not echo it in every report.
    let mut table = TableStyle::default();
    let mut table_active=false;
    let mut table_index=0usize;
    let mut previous_blank = true;
    let lines:Vec<&str>=stdout.lines().collect();
    let mut cursor=0;
    while cursor<lines.len(){
        let line=lines[cursor].trim_end_matches('\r');
        cursor+=1;
        if scalar_record(line).is_some(){
            let start=cursor-1;
            while cursor<lines.len()&&scalar_record(lines[cursor]).is_some(){cursor+=1;}
            let readings=lines[start..cursor].iter().filter_map(|line|scalar_record(line)).collect::<Vec<_>>();
            result.push_str(&report_layout::scalar_grid(&readings,width));
            previous_blank=false;table_active=false;table=TableStyle::default();continue;
        }
        if let Some(strip)=continuity_strip(line,width) {
            result.push_str(&style_line(line));result.push('\n');
            result.push_str(&strip);result.push('\n');
            previous_blank=false;table_active=false;table=TableStyle::default();continue;
        }
        if !line.trim().is_empty()
            && !(is_table_header(line) && table_columns(line).len()>=2)
            && lines.get(cursor).is_some_and(|s|report_layout::underline(s)) {
            cursor+=1;
            result.push_str(&Role::Title.paint(line.trim()));
            result.push('\n');
            previous_blank=false;
            table=TableStyle::default();
            table_active=false;
            continue;
        }
        // A run of fields becomes a component, not a series of unrelated
        // coloured strings. Help and fixed-width tables retain their syntax.
        if field_parts(line).is_some(){
            table_active=false;table=TableStyle::default();
            let start=cursor-1;
            while cursor<lines.len()&&field_parts(lines[cursor]).is_some(){cursor+=1;}
            let group=&lines[start..cursor];
            // Ordinary metadata does not become a display-size KPI merely
            // because there are two fields. Only explicit outcome fields lead.
            let top_level=start>0 && lines[..start].iter().filter(|l|!l.trim().is_empty()&&!report_layout::underline(l)).count()==1;
            if top_level && group.len()>=3 {
                if let Some(index)=group.iter().position(|line|is_status_field(line)
                    && field_parts(line).is_some_and(|(_,value)|status_color(value).is_some())) {
                    let (label,value)=field_parts(group[index]).unwrap();
                    result.push_str(&report_layout::feature_grid(&[(label,value,status_color(value).unwrap_or(VALUE))],width));
                    result.push('\n');
                    let rest:Vec<_>=group.iter().enumerate().filter_map(|(i,row)|(i!=index).then_some(*row)).collect();
                    result.push_str(&render_field_group(&rest,width));
                } else {result.push_str(&render_field_group(group,width));}
            } else {result.push_str(&render_field_group(group,width));}
            previous_blank=false;
            continue;
        }
        if is_table_header(line) && table_columns(line).len()>=2 {
            let count=table_columns(line).len();
            // A separator belongs to the column schema, not to a new headline.
            let first_data=if lines.get(cursor).is_some_and(|s|report_layout::underline(s)) {cursor+1}else{cursor};
            cursor=first_data;
            let start=cursor;
            while cursor<lines.len() && !lines[cursor].trim().is_empty()
                && lines[cursor].trim()!=line.trim() && table_columns(lines[cursor]).len()==count
                && field_parts(lines[cursor]).is_none() && !report_layout::underline(lines[cursor]) {
                cursor+=1;
            }
            if cursor>start {
                result.push_str(&report_layout::table(line,&lines[start..cursor],width));
                previous_blank=false;
                table=TableStyle::default();
                table_active=false;
                continue;
            }
            table = TableStyle::from_header(line);
            table_active=true;table_index=0;
            if display_width(line)<=width{
                result.push_str(&table_header_band(line,width));result.push('\n');
                previous_blank=false;
                continue;
            }
        } else if line.trim().is_empty() || (is_section_heading(line) && table_columns(line).len() <= 1) {
            table = TableStyle::default();table_active=false;
        }
        if table_active && !line.trim().is_empty() && !is_table_header(line)
            && table_columns(line).len()>=2 && display_width(line)<=width {
            result.push_str(&table_body_band(line,&table.row(line),width,table_index));
            result.push('\n');table_index+=1;previous_blank=false;continue;
        }
        // Do not carry column roles into unrelated prose or a different record schema.
        if table_active {table_active=false;table=TableStyle::default();}
        if line.trim().is_empty() {
            if !previous_blank { result.push('\n'); }
            previous_blank = true;
            continue;
        }
        if is_section_heading(line) && !is_table_header(line) && !previous_blank {
            if !result.ends_with("\n\n"){result.push('\n');}
        }
        previous_blank = false;
        let is_bullet = line.trim_start().starts_with("+ ");
        let fragments = if is_bullet || display_width(line) > width {
            wrap_line(line, width)
        } else {
            vec![line.to_owned()]
        };
        for fragment in fragments {
            let styled = if is_table_header(&fragment) {
                format!("{HEADING}{fragment}{RESET}")
            } else {table.row(&fragment)};
            result.push_str(&styled);
            result.push('\n');
        }
    }
    result.truncate(result.trim_end_matches('\n').len());
    result.push('\n');
    result
}

/// Backward-compatible entrypoint for non-GUI callers and unit tests.
#[allow(dead_code)]
pub fn decorate(command: &str, stdout: &str) -> String {
    decorate_at_width(command, stdout, 100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn future_command_help_is_structurally_styled() {
        let formatted = decorate_at_width(
            "futuretool help",
            "uso: futuretool help\nfuturetool inspect     Consulta el sistema\n",
            100,
        );
        assert!(formatted.contains(COMMAND));
        assert!(formatted.contains("futuretool inspect"));
    }

    #[test]
    fn generic_help_has_distinct_syntax_descriptions_and_no_duplicate_title() {
        let styled = decorate_at_width(
            "invented help",
            "invented help\nuso:\ninvented scan    Detecta equipos\n", 110,
        );
        assert_eq!(styled.matches("invented help").count(), 1);
        assert!(styled.contains(COMMAND));
        assert!(styled.contains(DETAILS));
        assert!(styled.contains("Detecta equipos"));
    }

    #[test]
    fn unknown_commands_get_the_same_layout_without_command_specific_rules() {
        let output = "REDES:\nNombre: Ethernet\nEstado: OPERATIVO\n";
        let styled = decorate_at_width("futura-herramienta", output, 100);
        assert!(styled.contains(HEADING));
        assert!(styled.contains(LABEL));
        assert!(styled.contains(GOOD));
        assert_eq!(decorate_at_width("futura-herramienta --csv", output, 100), output);
    }

    #[test]
    fn table_status_color_is_column_scoped() {
        let title = "NOMBRE    ESTADO    DETALLE";
        assert!(is_table_header(title));
        let style = TableStyle::from_header(title);
        assert_eq!(style.status, Some(1));
        let row = "Red A     ACTIVO    enlace conectado";
        assert!(style.row(row).contains(GOOD));
        let description = "Red A     desconocido    conectado";
        assert!(!style.row(description).contains(GOOD));
    }

    #[test]
    fn all_native_registry_commands_share_consistent_human_report_design() {
        let names = vec!["new-native-command".to_owned(), "sys".to_owned()];
        let output = "Estado: OPERATIVA\nDetalles:\nClave: valor\n";
        let formatted = decorate_registered_at_width("new-native-command", output, 95, &names);
        assert!(formatted.contains(HEADING));
        assert!(formatted.contains(GOOD));
        assert!(formatted.contains("Detalles:"));
        assert_eq!(
            decorate_registered_at_width("new-native-command --csv", output, 95, &names),
            output,
        );
        assert_eq!(
            decorate_registered_at_width("new-native-command | cat", output, 95, &names),
            output,
        );
    }
    #[test]
    fn report_headings_and_commands_have_distinct_roles() {
        let help = decorate_at_width(
            "sys", "Información:\nsys drivers --devices    dispositivos PnP conectados\n", 95
        );
        assert!(help.contains(HEADING));
        assert!(help.contains(COMMAND));
        assert!(!help.contains(PERFECT));
        assert!(!help.contains(GOOD));
        assert!(!help.contains("\\x1b[38;2;152;222;247m"));
    }

    #[test]
    fn semantic_colors_require_verified_status_fields() {
        assert!(style_line("Estado: CRÍTICO").contains(BAD));
        assert!(style_line("Estado: ADVERTENCIA").contains(CAUTION));
        assert!(style_line("Estado: OPERATIVA").contains(GOOD));
        assert!(style_line("Estado: PERFECTO").contains(PERFECT));
        assert!(!style_line("Descripción: dispositivos PnP conectados").contains(GOOD));
        assert!(!style_line("Texto: ERROR en un manual").contains(BAD));
        assert!(style_line("Error: acceso rechazado").contains(BAD));
        assert!(style_line("Advertencia: revisar conexión").contains(CAUTION));
        assert!(!style_live_line("Respuesta desde 10.0.0.1: bytes=32 tiempo=1ms TTL=64").contains(PERFECT));
    }

    #[test]
    fn scripts_and_machine_output_remain_unmodified() {
        let text = "STATE   VALUE\nUP      1\n";
        for command in ["notsh interfaces | cat", "notsh interfaces > out.txt",
            "notsh interfaces --json", "notsh interfaces --csv", "notsh interfaces; echo ok",
            "notsh interfaces --plain", "cat report.txt | more", "grep error report.txt > hits.txt"] {
            assert_eq!(decorate(command, text), text, "{command}");
        }
    }
    #[test]
    fn interactive_reports_use_the_same_identity_for_all_command_names() {
        let text = "STATE   VALUE\nUP      1\n";
        let expected = decorate("sys",text);
        assert_ne!(expected,text);
        for command in ["echo foo","cat report.txt","grep error report.txt"] {
            assert_eq!(decorate(command,text),expected);
            let mode = Formatter::mode(command,false);
            assert_eq!(Formatter::present(text,"",80,mode).stdout,text);
        }
    }

    #[test]
    fn doubled_windows_newlines_do_not_bypass_report_layout() {
        let input="EVENTOS\r\r\nOrigen: System\r\r\nEstado: CORRECTO\r\r\n";
        let normal="EVENTOS\nOrigen: System\nEstado: CORRECTO\n";
        let a=Formatter::present(input,"",80,OutputMode::Interactive);
        let b=Formatter::present(normal,"",80,OutputMode::Interactive);
        assert_eq!(a,b);
        assert_eq!(Formatter::present(input,"",80,OutputMode::Machine).stdout,input);
    }
    #[test]
    fn large_snapshot_requires_complete_schema(){
        let mut raw=String::from("CUENTAS\nOrigen: SAM\nCuentas: 20\n\nUSUARIO  ESTADO\n");
        for i in 0..20{raw.push_str(&format!("usuario{i}  Habilitada\n"));}
        let snapshot=table_snapshot(&raw,12).unwrap();
        assert_eq!(snapshot.values.len(),20);
        assert!(snapshot.details[19].contains("usuario19"));
        assert!(snapshot.details[0].contains("Origen: SAM"));
        assert!(table_snapshot(&raw,80).is_none());
        assert!(table_snapshot(&(raw+"Una nota fuera de la tabla\n"),12).is_none());
    }
    #[test]
    fn repeated_field_records_use_shared_inspector_without_losing_fields(){
        let raw="INTERFACES — 3 adaptadores\n\n[1] Filtro WFP\n  Estado: NO OPERATIVA\n  Tipo: Ethernet\n  IP: -\n  Diagnóstico: detalle completo\n\n[2] Wi-Fi\n  Estado: OPERATIVA\n  Tipo: Wi-Fi\n  IP: 192.168.1.87/24\n  IP: fe80::1\n\n[3] Ethernet\n  Estado: SIN ENLACE\n  Tipo: Ethernet\n  IP: -\n";
        let snapshot=field_record_snapshot(raw,12).unwrap();
        assert_eq!(snapshot.headers,["REGISTRO","ESTADO","TIPO","IP"]);
        assert_eq!(snapshot.values.len(),3);
        assert_eq!(snapshot.values[1][3],"192.168.1.87/24; fe80::1");
        assert!(snapshot.details[0].contains("Diagnóstico: detalle completo"));
        assert!(field_record_snapshot(raw,80).is_none());
        assert!(field_record_snapshot(&(raw.to_owned()+"nota sin esquema\n"),12).is_none());
    }
    #[test]
    fn header_first_tables_and_rate_units_are_recognized(){
        let mut raw=String::from("PID  DISCO B/s  RED B/s  PROCESO\n");
        for i in 0..20{raw.push_str(&format!("{i}  100  200  SYSTEM\n"));}
        let snapshot=table_snapshot(&raw,12).unwrap();
        assert_eq!(snapshot.values.len(),20);
        assert_eq!(snapshot.headers[1],"DISCO B/s");
        assert_eq!(snapshot.values[19][3],"SYSTEM");
        assert!(table_snapshot(&raw,80).is_none());
    }
    #[test]
    fn inspector_wraps_long_identifiers_without_discarding_characters(){
        let raw="ABCDEFGHIJKLMNOPQRSTUVWXYZ";
        assert_eq!(detail_lines(raw,10).concat(),raw);
        assert!(detail_lines(raw,10).iter().all(|s|display_width(s)<=8));
    }
    #[test]
    fn preserves_precoloured_terminal_data() {
        let ansi = "\x1b[31mError\x1b[0m\n";
        assert_eq!(decorate("sys info", ansi), ansi);
    }
    #[test]
    fn fields_keep_labels_distinct_from_values() {
        let rendered = style_line("  Estado: DESCONECTADO");
        assert!(rendered.contains(LABEL));
        assert!(rendered.contains(BAD));
        let rendered = style_line("  Estado: CONECTADO");
        assert!(rendered.contains(GOOD));
        assert!(!rendered.contains(BAD));
    }
    #[test]
    fn long_release_notes_wrap_before_terminal_edge() {
        let source = "  + Se instala un motor de informes nativos que consulta las APIs de Windows y produce resultados comprensibles sin perder datos de la conexión ni desbordar la pantalla.";
        let lines = wrap_line(source, 49);
        assert!(lines.len() > 2);
        assert!(lines.iter().all(|line| display_width(line) <= 49), "{lines:?}");
        assert!(lines.concat().contains("informes") && lines.concat().contains("pantalla"));
    }
    #[test]
    fn diagnosis_prioritizes_findings_and_preserves_evidence(){
        let input="DIAGNÓSTICO DE RED\nDestino: 10.6.11.7:443\nModo: solo lectura\n\n1. INTERFACES FÍSICAS\n  Estado: ENLACE DETECTADO\n  Evidencia: enlace físico\n\n1b. NAC / 802.1X CABLEADO\n  Estado: SIN PERFIL DOT3 CONFIRMADO\n  Autorización efectiva: NO VERIFICADA\n\n6. TCP\n  Estado: SIN CONEXIÓN\n  Error: connection timed out\n\nCONCLUSIÓN\n  Estado: REQUIERE REVISIÓN\n  ADVERTENCIA: No conecta TCP 443.\n\nEvidencia detallada: net routes\n";
        let out=decorate_at_width("notsh test 10.6.11.7",input,100);
        assert!(out.find("REQUIERE REVISIÓN").unwrap()<out.find("INTERFACES FÍSICAS").unwrap());
        assert!(out.contains(GOOD)&&out.contains(CAUTION)&&out.contains(BAD));
        assert!(out.contains("connection timed out")&&out.contains("NO VERIFICADA"));
        assert!(!out.contains("notsh test 10.6.11.7"));
        assert_eq!(decorate_at_width("notsh test 10.6.11.7 --csv",input,100),input);
    }

    #[test]
    fn help_sections_are_semantic_and_command_descriptions_are_not_statuses() {
        let out = decorate_at_width(
            "sys",
            "uso: sys SUBCOMANDO [opciones]\n\nInformación:\nsys info           resumen del equipo\nsys drivers --devices     dispositivos PnP conectados\n\nAdministración / auditoría de solo lectura:\n",
            110,
        );
        assert!(out.contains("Información:"));
        assert!(out.contains("Administración / auditoría"));
        assert!(out.contains(HEADING));
        assert!(out.contains(COMMAND));
        assert!(!style_line("sys drivers --devices     dispositivos PnP conectados").contains(GOOD));
    }
    #[test]
    fn preserves_fetch_logo_and_script_pipelines_as_is() {
        let fetch = "SST ASCII mascot content";
        assert_eq!(decorate_at_width("fetch", fetch, 80), fetch);
        assert_eq!(decorate_at_width("sys | cat", fetch, 80), fetch);
    }
    #[test]
    fn narrow_viewport_does_not_change_machine_reports() {
        let text = "  Estado: ACTIVO\n  Estado: SIN ENLACE\n";
        let rendered = decorate_at_width("notsh lan show interfaces", text, 42);
        assert!(rendered.contains(GOOD));
        assert!(rendered.contains(BAD));
    }
}

// Alternate-screen monitor layouts share the same visual roles.
use crate::core::ports::TerminalPanel;
#[cfg(test)]
pub const ACCENT:&str=HEADING;
pub const WARN:&str=CAUTION;
#[allow(dead_code)] // compatibility for legacy monitor adapters
pub const CONTENT:&str=DETAILS;
/// Style a whole terminal row, including empty cells. This ensures the
/// alternate-screen TUI has readable contrast independently of the wallpaper.
fn bounded_metric(label:&str,value:&str)->Option<(Metric,f32)> {
    let metric=Metric::named(label)?;
    if let Some(pair)=percent_metric(label,value) {return Some(pair);}
    if metric!=Metric::Utilization {return None;}
    let (used,total)=value.split_once('/')?;
    fn quantity(text:&str)->Option<(f32,&str)> {
        let mut words=text.split_whitespace();
        let n=words.next()?.replace(',',".").parse::<f32>().ok()?;
        let unit=words.next().unwrap_or("");
        if words.next().is_some(){return None;}
        Some((n,unit))
    }
    let (used,left_unit)=quantity(used)?;
    let (total,right_unit)=quantity(total)?;
    if !left_unit.is_empty()&&!right_unit.is_empty()&&left_unit!=right_unit{return None;}
    (used.is_finite()&&total.is_finite()&&total>0.&&used>=0.&&used<=total).then_some((metric,100.*used/total))
}

/// A reserved, three-row metric region transports a real bounded value.
/// The encoded RGB is a semantic token, never a user-visible color.
fn metric_marker(metric:Metric,value:f32)->(u8,u8,u8){
    (17,match metric{Metric::Cpu=>220,Metric::Utilization=>221,Metric::Loss=>222},value.round().clamp(0.,100.) as u8)
}
pub(super) fn decode_metric_marker(rgb:(u8,u8,u8))->Option<(Metric,f32)>{
    if rgb.0!=17 || rgb.2>100{return None;}
    let metric=match rgb.1{220=>Metric::Cpu,221=>Metric::Utilization,222=>Metric::Loss,_=>return None};
    Some((metric,f32::from(rgb.2)))
}

/// Shared monitor summary layout; caller supplies facts and viewport only.
/// When space is limited, preserve facts as text rather than microscopic gauges.
pub fn monitor_summary(text:&str,width:usize,budget:usize)->Vec<String>{
    let parts=text.split('·').map(str::trim).filter(|part|!part.is_empty()).collect::<Vec<_>>();
    let metrics=parts.iter().filter_map(|part|{
        let (name,value)=field_parts(part)?;
        bounded_metric(name,value).map(|(metric,n)|(name,value,metric,n))
    }).collect::<Vec<_>>();
    let other=parts.iter().copied().filter(|part|
        field_parts(part).and_then(|(name,value)|bounded_metric(name,value)).is_none()
    ).collect::<Vec<_>>();
    if !metrics.is_empty() && metrics.len()<=3 {
        if let Some(mut rows)=report_layout::metric_grid(&metrics,width) {
            if !other.is_empty(){
                rows.extend(wrap_line(&other.join("   ·   "),width).iter().map(|line|Role::Detail.paint(line)));
            }
            if rows.len()<=budget.max(1){return rows;}
        }
    }
    let mut rows=wrap_line(text.trim(),width).iter().map(|line|Role::Detail.paint(line)).collect::<Vec<_>>();
    let available=budget.max(1);
    if rows.len()>available {
        let hidden=rows.len().saturating_sub(available).saturating_add(1);
        rows.truncate(available.saturating_sub(1));
        rows.push(Role::Detail.paint(&shorten(&format!("+ {hidden} líneas de resumen"),width)));
    }
    rows
}

pub fn monitor_row(
    buffer: &mut String,
    text: &str,
    width: usize,
    foreground: &str,
    background: &str,
) {
    let visible=shorten(text,width);
    let heading=foreground==HEADING&&background==SURFACE_HEAD;
    let surface=!matches!(background,SURFACE|SURFACE_ALT|SURFACE_HEAD);
    if heading {buffer.push_str(&self::background(REPORT_HEADER_RGB));}else if surface {buffer.push_str(background);}
    buffer.push_str(foreground);
    buffer.push_str(&visible);
    if surface {buffer.push_str(&" ".repeat(width.saturating_sub(display_width(&visible))));}
    buffer.push_str("\x1b[0m\r\n");
}


/// Fixed-width live rows preserve alignment, background and per-cell role.
pub fn monitor_cells(buffer:&mut String,cells:&[(&str,Role)],width:usize,background:&str){
    let mut used=0;
    let surface=!matches!(background,SURFACE|SURFACE_ALT|SURFACE_HEAD);
    if surface{buffer.push_str(background);}
    for (text,role) in cells{
        if used>=width{break;}
        let part=shorten(text,width-used);
        used+=display_width(&part);
        buffer.push_str(role.ansi());buffer.push_str(&part);
    }
    if surface{buffer.push_str(&" ".repeat(width.saturating_sub(used)));}
    buffer.push_str("\x1b[0m\r\n");
}

/// One selectable record, without graphics or coordinates in the producer.
pub struct MonitorRecord {
    pub values: Vec<String>,
    pub selected: bool,
    pub previous: Option<(usize,f32)>,
}

/// Shared measured table for fixed-height monitors. Selection, alignment,
/// semantic tones, column allocation and row surfaces belong here.
pub fn monitor_table(buffer:&mut String,headers:&[&str],records:&[MonitorRecord],width:usize,row_budget:usize) {
    measured_table(buffer,headers,records,width,row_budget,false);
}
pub fn monitor_live_table(buffer:&mut String,headers:&[&str],records:&[MonitorRecord],width:usize,row_budget:usize) {
    measured_table(buffer,headers,records,width,row_budget,true);
}
fn measured_table(buffer:&mut String,headers:&[&str],records:&[MonitorRecord],width:usize,row_budget:usize,live:bool) {
    let count=headers.len();
    if count==0{return;}
    let prefix=2usize;
    let gap=2usize;
    // Reserve the angular tip for every row, keeping column positions
    // unchanged when selection moves. The selected outline uses this margin.
    let tail=0usize;
    let budget=width.saturating_sub(prefix+gap*(count-1)+tail);
    let schema=headers.join("  ");let style=TableStyle::from_header(&schema);
    let mut sizes=headers.iter().map(|s|display_width(s).max(3)).collect::<Vec<_>>();
    for record in records {
        for (i,value) in record.values.iter().take(count).enumerate(){sizes[i]=sizes[i].max(display_width(value)+usize::from(live&&style.status==Some(i))*2);}
    }
    while sizes.iter().sum::<usize>()>budget {
        let Some((i,_))=sizes.iter().enumerate().filter(|(_,w)|**w>1).max_by_key(|(_,w)|**w)else{break;};
        sizes[i]-=1;
    }
    let numeric=(0..count).map(|i|!records.is_empty()&&records.iter().all(|row|row.values.get(i).is_some_and(|v|v.trim().parse::<f64>().is_ok()))).collect::<Vec<_>>();
    let pad=|value:&str,i:usize,right:bool|{
        let part=shorten(value,sizes[i]);
        let blank=" ".repeat(sizes[i].saturating_sub(display_width(&part)));
        if right{format!("{blank}{part}")}else{format!("{part}{blank}")}
    };
    let header=headers.iter().enumerate().map(|(i,label)|pad(label,i,numeric[i])).collect::<Vec<_>>().join("  ");
    buffer.push_str(&Role::Title.paint(&format!("  {header}")));buffer.push_str("\r\n");
    for record in records.iter().take(row_budget){
        let mut row=if record.selected{Role::Command.paint("› ")}else{"  ".to_owned()};
        for i in 0..count {
            if i>0{row.push_str("  ");}
            let value=record.values.get(i).map(String::as_str).unwrap_or("—");
            let previous=record.previous.filter(|(column,_)|*column==i).map(|(_,value)|value);
            let tone=Metric::named(headers[i]).and_then(|metric|{
                let n=value.trim().trim_end_matches('%').replace(',',".").parse::<f32>().ok()?;
                Some(metric.role(n,previous).ansi())
            }).or_else(||style.tone(i,value))
              .unwrap_or(if numeric[i]||i==0{VALUE}else{DETAILS});
            let part=shorten(value,sizes[i]);
            let blank=" ".repeat(sizes[i].saturating_sub(display_width(&part)));
            if numeric[i]{row.push_str(&blank);}
            let dynamic=live&&!record.selected&&style.status==Some(i)&&part==value&&!numeric[i]&&blank.len()>=2;
            if dynamic&&matches!(tone,GOOD|CAUTION|BAD){
                let state=if tone==GOOD{0}else if tone==CAUTION{1}else{2};
                row.push_str(&background((18,232,state)));row.push_str(tone);row.push_str(&part);row.push_str("  ");row.push_str(RESET);row.push_str(&blank[2..]);
            }else{
                if !record.selected&&style.state_column(i)&&part==value{row.push_str(&paint_state_cell(&part,tone));}
                else{row.push_str(tone);row.push_str(&part);row.push_str(RESET);}
                if !numeric[i]{row.push_str(&blank);}
            }
        }
        if record.selected{row.push_str(&" ".repeat(tail));}
        buffer.push_str(&row);buffer.push_str(RESET);buffer.push_str("\r\n");
    }
    for _ in records.len().min(row_budget)..row_budget{
        monitor_row(buffer,"",width,Role::Detail.ansi(),SURFACE);
    }
}

/// A complete flat record table, with optional title and explicit context.
/// The viewer may only consume the entire report when its schema is proven:
/// no multi-section reports, arbitrary prose, partial rows or trailing evidence.
struct RecordSnapshot {
    title:String,
    headers:Vec<String>,
    values:Vec<Vec<String>>,
    details:Vec<String>,
}
fn table_snapshot(stdout:&str,height:usize)->Option<RecordSnapshot>{
    if height<8 || stdout.contains(['\x1b','\0','\u{8}']){return None;}
    let clean=normalize_report_newlines(std::borrow::Cow::Borrowed(stdout));
    if clean.contains('\r'){return None;}
    let lines=clean.lines().map(str::trim_end).filter(|s|!s.trim().is_empty()).collect::<Vec<_>>();
    let index=lines.iter().position(|line|is_table_header(line)&&table_columns(line).len()>=2)?;
    if index>8{return None;}
    // A header-first table (native processes/resources, for example) is
    // equally valid. A title must not be a prerequisite for compact viewing.
    let (title,context)=if index==0 { ("REGISTROS",Vec::new()) } else {
        let title=lines[0].trim();
        if !is_section_heading(title)||field_parts(title).is_some(){return None;}
        (title,lines[1..index].iter().copied().filter(|s|!report_layout::underline(s)).collect::<Vec<_>>())
    };
    if context.iter().any(|s|field_parts(s).is_none()){return None;}
    let cells=|s:&str|table_columns(s).into_iter().map(|(a,b)|s[a..b].trim().to_owned()).collect::<Vec<_>>();
    let headers=cells(lines[index]);
    if headers.len()>10||headers.len()<2{return None;}
    // A route table needs its relationship graphic rather than a generic list.
    if headers.iter().any(|h|matches!(h.as_str(),"GATEWAY"|"NEXT HOP"|"PUERTA DE ENLACE")){return None;}
    let first=index+1+usize::from(lines.get(index+1).is_some_and(|s|report_layout::underline(s)));
    let rows=lines.get(first..)?;
    if rows.len()<=height.saturating_sub(4){return None;}
    let mut values=Vec::with_capacity(rows.len());
    let mut details=Vec::with_capacity(rows.len());
    for row in rows{
        if report_layout::underline(row)||*row==lines[index]{return None;}
        let data=cells(row);
        if data.len()!=headers.len(){return None;}
        let mut detail=context.join("\n");
        if !detail.is_empty(){detail.push_str("\n\n");}
        for (header,value) in headers.iter().zip(&data){
            detail.push_str(header);detail.push_str(": ");detail.push_str(value);detail.push('\n');
        }
        details.push(detail);values.push(data);
    }
    Some(RecordSnapshot{title:title.to_owned(),headers,values,details})
}

/// Recognize repeated, numbered field records independently of the command.
/// Every record must have the same core schema; all source fields, including
/// repeated and optional fields, remain available in the shared inspector.
fn field_record_snapshot(stdout:&str,height:usize)->Option<RecordSnapshot>{
    if height<8 || stdout.contains(['\x1b','\0','\u{8}']){return None;}
    let clean=normalize_report_newlines(std::borrow::Cow::Borrowed(stdout));
    if clean.contains('\r'){return None;}
    let lines=clean.lines().filter(|line|!line.trim().is_empty()).collect::<Vec<_>>();
    fn record_heading(line:&str)->Option<(usize,&str)>{
        if line.starts_with(char::is_whitespace){return None;}
        let (index,name)=line.strip_prefix('[')?.split_once("] ")?;
        let index=index.parse::<usize>().ok()?;
        let name=name.trim();
        (!name.is_empty()&&index>0).then_some((index,name))
    }
    let title=lines.first()?.trim();
    if title.is_empty()||field_parts(title).is_some()||record_heading(title).is_some(){return None;}
    let mut records:Vec<(&str,Vec<(&str,&str)>,Vec<&str>)>=Vec::new();
    for &line in &lines[1..]{
        if let Some((index,name))=record_heading(line){
            if index!=records.len()+1{return None;}
            records.push((name,Vec::new(),vec![line]));
        }else{
            if !line.starts_with(char::is_whitespace){return None;}
            let (key,value)=field_parts(line)?;
            let record=records.last_mut()?;
            record.1.push((key.trim(),value.trim()));
            record.2.push(line);
        }
    }
    if records.len()<2||records.iter().any(|r|r.1.len()<2){return None;}
    let expanded=1+records.iter().map(|r|r.2.len()+1).sum::<usize>();
    if expanded<=height.saturating_sub(4){return None;}
    let mut common:Vec<&str>=Vec::new();
    for &(key,_) in &records[0].1{
        if !common.contains(&key)&&records.iter().all(|r|r.1.iter().any(|(k,_)|*k==key)){
            common.push(key);
        }
    }
    if common.len()<2{return None;}
    // Prefer explicit state, then identity/classification and short scalar fields.
    // Do not invent a status, group, or importance from the producer name.
    let rank=|key:&str|->u8{
        let lower=key.to_lowercase();
        if matches!(lower.as_str(),"estado"|"status"|"state"){0}
        else if matches!(lower.as_str(),"tipo"|"type"|"clase"|"class"){1}
        else if matches!(lower.as_str(),"ip"|"ipv4"|"dirección ip"|"address"){2}
        else if status_label(key){4}
        else{3}
    };
    common.retain(|key|records.iter().all(|r|{
        r.1.iter().filter(|(k,_)|k==key).all(|(_,v)|display_width(v)<=48)
    }));
    common.sort_by_key(|key|rank(key));
    common.truncate(3);
    let mut headers=vec!["REGISTRO".to_owned()];
    headers.extend(common.iter().map(|key|key.to_uppercase()));
    let mut values=Vec::new();
    let mut details=Vec::new();
    for (name,fields,raw) in records{
        let mut row=vec![name.to_owned()];
        for key in &common{
            row.push(fields.iter().filter(|(k,_)|k==key)
                .map(|(_,v)|*v).collect::<Vec<_>>().join("; "));
        }
        values.push(row);
        details.push(raw.join("\n"));
    }
    Some(RecordSnapshot{title:title.to_owned(),headers,values,details})
}

/// Select a viewport-based list only for a verified, oversized snapshot.
/// Raw data, short reports and multi-section reports retain normal rendering.
pub fn browse_large_report(stdout:&str,stderr:&str,mode:OutputMode,height:u16,
    factory:&dyn crate::core::ports::TerminalFactory,cancelled:&dyn Fn()->bool)->anyhow::Result<bool>{
    if mode!=OutputMode::Interactive||!stderr.trim().is_empty(){return Ok(false);}
    let Some(snapshot)=table_snapshot(stdout,usize::from(height))
        .or_else(||field_record_snapshot(stdout,usize::from(height)))else{return Ok(false);};
    let headers=snapshot.headers.iter().map(String::as_str).collect::<Vec<_>>();
    let mut terminal=factory.alternate_screen()?;
    browse_records_with_details(terminal.as_mut(),&snapshot.title,&headers,&snapshot.values,Some(&snapshot.details),cancelled)?;
    Ok(true)
}

/// Browse a stable snapshot in the existing semantic table. Only actual
/// selection and record position produce graphical navigation marks.
pub fn browse_records(
    terminal:&mut dyn crate::core::ports::TerminalSession,
    title:&str,headers:&[&str],values:&[Vec<String>],cancelled:&dyn Fn()->bool,
)->anyhow::Result<()>{
    browse_records_with_details(terminal,title,headers,values,None,cancelled)
}

/// Shared record inspector. Details retain every source line; the table
/// and the inspection view occupy the same viewport, never the scrollback.
pub fn browse_records_with_details(
    terminal:&mut dyn crate::core::ports::TerminalSession,
    title:&str,headers:&[&str],values:&[Vec<String>],details:Option<&[String]>,cancelled:&dyn Fn()->bool,
)->anyhow::Result<()>{
    use crate::core::ports::TerminalKey;
    use std::time::Duration;
    anyhow::ensure!(details.is_none_or(|d|d.len()==values.len()),"Datos de inspección inconsistentes");
    let mut inspected=false;
    let mut detail_offset=0usize;
    let mut selected=0usize;
    let mut offset=0usize;
    let mut previous_size=None;
    let mut dirty=true;
    loop{
        if cancelled(){break;}
        let size=terminal.size()?;
        if previous_size!=Some(size){dirty=true;previous_size=Some(size);}
        let width=usize::from(size.0).saturating_sub(1).max(1);
        let height=usize::from(size.1).max(1);
        let capacity=height.saturating_sub(4);
        if capacity>0 {
            if selected<offset{offset=selected;}
            if selected>=offset.saturating_add(capacity){offset=selected+1-capacity;}
            offset=offset.min(values.len().saturating_sub(capacity));
        }
        if dirty{
            let mut out=String::new();
            if height<5 {
                out.push_str(&Role::Label.paint(&shorten("Amplía la consola · Esc salir",width)));
            }else{
                monitor_row(&mut out,&format!("  {title}"),width,HEADING,SURFACE_HEAD);
                let folio=if values.is_empty(){"0 / 0".to_owned()}else{format!("{} / {}",selected+1,values.len())};
                if !values.is_empty()&&width>=display_width(&folio)+5{
                    let position=format!("{:02}",selected+1);
                    out.push_str(&background(NUMERIC_FOLIO_RGB));out.push_str(HEADING);out.push_str(&position);out.push_str(RESET);
                    out.push_str("  ");out.push_str(&Role::Label.paint(&format!("/ {} registros",values.len())));out.push_str("\r\n");
                }else{monitor_row(&mut out,&folio,width,LABEL,SURFACE);}
                if inspected {
                    let lines=detail_lines(details.and_then(|d|d.get(selected)).map(String::as_str).unwrap_or(""),width);
                    let body=capacity.max(1);
                    detail_offset=detail_offset.min(lines.len().saturating_sub(body));
                    monitor_row(&mut out,&format!("  DETALLE   Líneas {}–{} / {}",detail_offset+1,(detail_offset+body).min(lines.len()),lines.len()),width,HEADING,SURFACE_ALT);
                    for line in lines.iter().skip(detail_offset).take(body){
                        if let Some((key,value))=field_parts(line){
                            let label=format!("  {key}: ");
                            monitor_cells(&mut out,&[(&label,Role::Label),(value,Role::Detail)],width,SURFACE);
                        }else{
                            monitor_row(&mut out,line,width,DETAILS,SURFACE);
                        }
                    }
                    monitor_row(&mut out,"↑↓ / PgUp/PgDn · Enter/Esc Volver · q Salir",width,LABEL,SURFACE);
                }else{
                    let end=offset.saturating_add(capacity).min(values.len());
                    let records=values[offset..end].iter().enumerate().map(|(i,row)|MonitorRecord{
                        values:row.clone(),selected:offset+i==selected,previous:None,
                    }).collect::<Vec<_>>();
                    monitor_table(&mut out,headers,&records,width,records.len());
                    let hint=if details.is_some(){"↑↓ Mover · PgUp/PgDn · Enter Detalle · Esc Salir"}else{"↑↓ Mover · PgUp/PgDn · Esc Salir"};
                    monitor_row(&mut out,hint,width,LABEL,SURFACE);
                }
                if out.ends_with("\r\n"){out.truncate(out.len()-2);}
            }
            terminal.clear()?;terminal.write(&out)?;terminal.flush()?;dirty=false;
        }
        let Some(key)=terminal.poll_key(Duration::from_millis(100))? else{continue;};
        let last=values.len().saturating_sub(1);
        if inspected{
            match key{
                TerminalKey::Char('q'|'Q')=>break,
                TerminalKey::Enter|TerminalKey::Escape=>{inspected=false;detail_offset=0;},
                TerminalKey::Up=>detail_offset=detail_offset.saturating_sub(1),
                TerminalKey::Down=>detail_offset=detail_offset.saturating_add(1),
                TerminalKey::PageUp=>detail_offset=detail_offset.saturating_sub(capacity.max(1)),
                TerminalKey::PageDown=>detail_offset=detail_offset.saturating_add(capacity.max(1)),
                TerminalKey::Home=>detail_offset=0,
                TerminalKey::End=>detail_offset=usize::MAX,
                _=>continue,
            }
            dirty=true;continue;
        }
        match key{
            TerminalKey::Escape|TerminalKey::Char('q'|'Q')=>break,
            TerminalKey::Enter if details.is_some()&&!values.is_empty()=>{inspected=true;detail_offset=0;},
            TerminalKey::Up=>selected=selected.saturating_sub(1),
            TerminalKey::Down=>selected=selected.saturating_add(1).min(last),
            TerminalKey::PageUp=>selected=selected.saturating_sub(capacity.max(1)),
            TerminalKey::PageDown=>selected=selected.saturating_add(capacity.max(1)).min(last),
            TerminalKey::Home=>selected=0,
            TerminalKey::End=>selected=last,
            _=>continue,
        }
        dirty=true;
    }
    Ok(())
}

fn detail_lines(text:&str,width:usize)->Vec<String>{
    // Do not shorten evidence. Break long unspaced paths and identifiers at
    // character boundaries, retaining their complete contents in the inspector.
    let limit=width.saturating_sub(2).max(1);
    let mut rows=Vec::new();
    for line in text.lines(){
        let mut row=String::new();
        for c in line.chars(){
            let c=if c=='\t'{' '}else if c.is_control(){'�'}else{c};
            if !row.is_empty()&&display_width(&row)+display_width(&c.to_string())>limit{
                rows.push(std::mem::take(&mut row));
            }
            row.push(c);
        }
        rows.push(row);
    }
    if rows.is_empty(){rows.push("Sin detalle disponible".to_owned());}
    rows
}

/// Semantic component transport. These reserved surfaces encode layout roles,
/// not a palette; native renderers resolve them independently of command names.
pub const EXPANSION_RGB: (u8,u8,u8) = (61,56,54);
pub(super) const INSPECTION_RGB:(u8,u8,u8)=(18,228,1);
pub const GROUP_FIELDS_RGB: (u8,u8,u8) = (30,32,33);
pub(super) const CONTINUITY_OK_RGB:(u8,u8,u8)=(18,224,1);
pub(super) const CONTINUITY_LOST_RGB:(u8,u8,u8)=(18,224,2);
fn route_marker(count:usize)->(u8,u8,u8){(18,223,count.min(4) as u8)}
pub(super) fn decode_route_marker(rgb:(u8,u8,u8))->Option<u8>{
    (rgb.0==18&&rgb.1==223&&(2..=4).contains(&rgb.2)).then_some(rgb.2)
}

/// Only an explicit, internally consistent count is eligible. Aggregate
/// cells represent totals, not an invented sequence of individual replies.
fn continuity_strip(line:&str,width:usize)->Option<String>{
    static SENT:std::sync::OnceLock<regex::Regex>=std::sync::OnceLock::new();
    static RECEIVED:std::sync::OnceLock<regex::Regex>=std::sync::OnceLock::new();
    static LOST:std::sync::OnceLock<regex::Regex>=std::sync::OnceLock::new();
    let count=|slot:&'static std::sync::OnceLock<regex::Regex>,pattern:&str|
        slot.get_or_init(||regex::Regex::new(pattern).expect("valid counter schema"))
            .captures(line).and_then(|c|c.get(1)).and_then(|m|m.as_str().parse::<u32>().ok());
    let sent=count(&SENT,r"(?i)\b(?:enviados|sent)\s*[:=]\s*(\d+)")?;
    let received=count(&RECEIVED,r"(?i)\b(?:recibidos|received)\s*[:=]\s*(\d+)")?;
    let lost=sent.checked_sub(received)?;
    if sent==0||count(&LOST,r"(?i)\b(?:perdidos|lost)\s*[:=]\s*(\d+)").is_some_and(|n|n!=lost){return None;}
    let label=format!("Continuidad  {received}/{sent}   Pérdidas {lost}");
    let free=width.saturating_sub(display_width(&label)+3);
    if free<5{return None;}
    let mut out=format!("{}{label}{RESET}   ",Role::Detail.ansi());
    if sent<=24&&free>=sent as usize {
        out.push_str(&background(CONTINUITY_OK_RGB));
        out.push_str(&" ".repeat(received as usize));
        out.push_str(&background(CONTINUITY_LOST_RGB));
        out.push_str(&" ".repeat(lost as usize));
        out.push_str(RESET);
    }else {
        out.push_str(&meter(Metric::Loss,100.*lost as f32/sent as f32,free.min(18)));
    }
    Some(out)
}

/// Reusable expandable record. Producers supply data and interaction state;
/// this formatter owns the header, field alignment and responsive row budget.
pub struct ExpandableFields {
    title: String,
    fields: Vec<(String,String,Role)>,
}
impl ExpandableFields {
    pub fn new(title: impl Into<String>) -> Self {
        Self { title: title.into(), fields: Vec::new() }
    }
    pub fn field(&mut self, label: impl Into<String>, value: impl Into<String>, role: Role) {
        self.fields.push((label.into(),value.into(),role));
    }
    fn layout(&self,width:usize)->Vec<Vec<(String,Role)>> {
        let width=width.max(1);
        let indent=4usize.min(width.saturating_sub(1));
        let safe=|value:&str|value.chars().map(|c|if c.is_control(){'�'}else{c}).collect::<String>();
        let mut rows=Vec::new();
        let mut row=vec![(" ".repeat(indent),Role::Label)];
        let mut used=indent;
        for (label,value,role) in &self.fields {
            let label=safe(label);let value=safe(value);
            let prefix=format!("{label}  ");
            let need=display_width(&prefix)+display_width(&value);
            let gap=if used>indent{4}else{0};
            if used>indent&&used+gap+need>width{
                rows.push(std::mem::take(&mut row));
                row.push((" ".repeat(indent),Role::Label));used=indent;
            }
            if need>width.saturating_sub(indent){
                if used>indent {
                    rows.push(std::mem::take(&mut row));
                    row.push((" ".repeat(indent),Role::Label));used=indent;
                }
                for part in reference_lines(&format!("{label}:"),width.saturating_sub(indent)){
                    rows.push(vec![(" ".repeat(indent),Role::Label),(part,Role::Label)]);
                }
                for part in reference_lines(&value,width.saturating_sub(indent)){
                    rows.push(vec![(" ".repeat(indent),Role::Label),(part,*role)]);
                }
                continue;
            }
            if used>indent{
                row.push(("    ".into(),Role::Label));used+=4;
            }
            row.push((prefix,Role::Label));row.push((value,*role));used+=need;
        }
        if used>indent{rows.push(row);}
        rows
    }
    pub fn body_rows(&self,width:usize)->usize { self.layout(width).len() }
    pub fn render(&self,buffer:&mut String,width:usize,expanded:bool) {
        let marker=if expanded {"−"}else{"+"};
        let safe=self.title.chars().map(|c|if c.is_control(){'�'}else{c}).collect::<String>();
        let title=shorten(&format!("  {marker} {safe}"),width.saturating_sub(2));
        buffer.push_str(&Role::Command.paint(&title));buffer.push_str("\r\n");
        if !expanded {return;}
        let surface=background(GROUP_FIELDS_RGB);
        for row in self.layout(width) {
            let refs=row.iter().map(|(s,r)|(s.as_str(),*r)).collect::<Vec<_>>();
            monitor_cells(buffer,&refs,width,&surface);
        }
    }
}

/// Fixed-height navigation pages share the monitor surfaces and text roles.
/// The controller supplies the selected row; no selection is inferred from
/// user-visible text. Leave a real right margin for the angular active row.
pub(super) const NAV_FOLIO_RGB:(u8,u8,u8)=(18,229,1);
pub(super) const NAV_SELECTED_RGB:(u8,u8,u8)=(18,229,2);
pub(super) const NAV_ACTION_RGB:(u8,u8,u8)=(18,229,3);
pub(super) fn decode_dynamic_marker(rgb:(u8,u8,u8))->Option<i32>{(rgb.0==18&&rgb.1==232&&rgb.2<=2).then_some(i32::from(rgb.2))}
pub(super) const COMPACT_TITLE_RGB:(u8,u8,u8)=(18,229,4);
pub(super) const NUMERIC_FOLIO_RGB:(u8,u8,u8)=(18,229,5);
// Existing operational critical threshold for packet loss, not a fabricated
// sensor or link-specific limit. The value is printed beside the scale.
pub(super) const LOSS_CRITICAL_PERCENT:f32=5.0;
pub(super) fn threshold_marker(value:f32)->(u8,u8,u8){(18,231,value.round().clamp(0.,100.) as u8)}
pub(super) fn decode_threshold_marker(rgb:(u8,u8,u8))->Option<f32>{
    (rgb.0==18&&rgb.1==231&&rgb.2<=100).then_some(f32::from(rgb.2)/100.)
}
pub(super) fn proportion_marker(ratio:f32)->(u8,u8,u8){(18,230,(ratio.clamp(0.,1.)*100.).round() as u8)}
pub(super) fn decode_proportion_marker(rgb:(u8,u8,u8))->Option<f32>{
    (rgb.0==18&&rgb.1==230&&rgb.2<=100).then_some(f32::from(rgb.2)/100.)
}
fn proportion_field(label:&str,value:&str)->Option<f32>{
    if !matches!(label.trim().to_lowercase().as_str(),"habilitadas"|"equipos con respuesta"|"cuentas habilitadas"){return None;}
    let (a,b)=value.split_once('/')?;
    let a=a.trim().parse::<u32>().ok()?;let b=b.trim().parse::<u32>().ok()?;
    (b>0&&a<=b).then_some(a as f32/b as f32)
}
fn navigation_actions(footer:&str,width:usize)->String{
    let mut result=String::new();let mut used=0;
    for item in footer.split('·').map(str::trim).filter(|v|!v.is_empty()){
        let Some((key,action))=item.split_once(' ')else{
            return Role::Label.paint(&shorten(footer,width));
        };
        if !matches!(key.to_lowercase().as_str(),"↑↓"|"←→"|"enter"|"esc"|"backspace"|"q"|"espacio"|"tab"|"pgup/pgdn"|"f1"|"ctrl+f"){
            return Role::Label.paint(&shorten(footer,width));
        }
        let need=display_width(item)+2+usize::from(used>0)*3;
        if used+need>width{return Role::Label.paint(&shorten(footer,width));}
        if used>0{result.push_str("   ");}
        result.push_str(&background(NAV_ACTION_RGB));result.push(' ');result.push_str(COMMAND);result.push_str(key);result.push(' ');result.push_str(RESET);
        result.push(' ');result.push_str(&Role::Detail.paint(action));used+=need;
    }
    result
}
pub fn navigation_page(title:&str,lines:&[String],selected:Option<usize>,folio:Option<(usize,usize)>,footer:&str,cols:u16,rows:u16)->String {
    let width=usize::from(cols).saturating_sub(3).max(1);
    let height=usize::from(rows).max(1);
    let body=height.saturating_sub(4).min(28);
    let safe=|value:&str|value.chars().map(|c|if c.is_control(){'�'}else{c}).collect::<String>();
    let mut out=String::from("\x1b[0m\x1b[2J\x1b[H");
    if height<=3 {
        monitor_row(&mut out,&safe(title),width,Role::Title.ansi(),SURFACE);
        if height>=2 {monitor_row(&mut out,&safe(footer),width,Role::Label.ansi(),SURFACE);}
        if out.ends_with("\r\n"){out.truncate(out.len()-2);}
        return out;
    }
    // Use the primary heading marker directly instead of an ASCII box.
    let title=shorten(&safe(title),width.saturating_sub(2));
    out.push_str(&background(REPORT_HEADER_RGB));
    out.push_str("  ");out.push_str(Role::Title.ansi());out.push_str(&title);
    out.push_str(RESET);out.push_str("\r\n");
    if let Some((position,total))=folio.filter(|&(p,t)|p>0&&p<=t){
        let value=format!("{position} / {total}");
        if width>=display_width(&value)+5{
            out.push_str("  ");out.push_str(&background(NAV_FOLIO_RGB));out.push_str("  ");out.push_str(RESET);
            out.push(' ');out.push_str(&Role::Label.paint(&value));
        }else{out.push_str(&Role::Label.paint(&shorten(&value,width)));}
    }
    out.push_str("\r\n");
    for i in 0..body {
        let value=lines.get(i).map(String::as_str).unwrap_or("");
        let value=safe(value);
        if value.trim().is_empty(){out.push_str("\r\n");continue;}
        let value=shorten(&value,width.saturating_sub(3));
        if selected.is_none() {
            let heading=is_section_heading(value.trim())||matches!(value.trim().to_lowercase().trim_end_matches(':'),"uso"|"sintaxis"|"opciones"|"ejemplos"|"permisos"|"recuperación"|"qué hace"|"subcomandos");
            out.push_str(&if heading{Role::Title.paint(value.trim())}else if value.starts_with("  "){Role::Command.paint(&value)}else{Role::Detail.paint(&value)});
        }else if selected==Some(i) {
            // A compact selector is a real navigation control; its marker is
            // separate from the table's selected-record surface.
            let clean=value.trim_start_matches(['›','>',' ']);
            if let Some((label,description))=help_pair(clean){
                out.push_str(&background(NAV_SELECTED_RGB));out.push_str(" › ");out.push_str(COMMAND);out.push_str(label);out.push_str("  ");out.push_str(RESET);
                out.push_str("  ");out.push_str(&Role::Detail.paint(&shorten(description,width.saturating_sub(display_width(label)+7))));
            }else{
                out.push_str(&background(NAV_SELECTED_RGB));out.push_str(" › ");out.push_str(COMMAND);out.push_str(&shorten(clean,width.saturating_sub(5)));out.push_str("  ");out.push_str(RESET);
            }
        }else{
            out.push_str("   ");
            if let Some((label,description))=help_pair(&value){
                out.push_str(&Role::Value.paint(label));
                let gap=value.find(description).unwrap_or(label.len()).saturating_sub(label.len());
                out.push_str(&" ".repeat(gap.max(2)));out.push_str(&Role::Detail.paint(description));
            }else{out.push_str(&Role::Detail.paint(&value));}
        }
        out.push_str("\r\n");
    }
    if height>=4 {out.push_str("\r\n");}
    out.push_str(&navigation_actions(&safe(footer),width));out.push_str("\r\n");
    // No final newline: a full-height screen must not scroll its header off.
    if out.ends_with("\r\n"){out.truncate(out.len()-2);}
    out.push_str(RESET);
    out
}

/// Actual observed activity: encoded ratio for a reserved single-row scale.
/// The data producer supplies counts of measured intervals, never samples
/// inferred from the number of processes or rows currently visible.
pub(super) fn decode_activity_marker(rgb:(u8,u8,u8))->Option<f32>{
    (rgb.0==18&&rgb.1==227&&rgb.2<=100).then_some(f32::from(rgb.2)/100.)
}

pub struct LiveScreen {
    text: String,
    line: usize,
    panels: Vec<TerminalPanel>,
    width: usize,
}

impl LiveScreen {
    pub fn new() -> Self {
        Self { text: String::new(), line: 0, panels: Vec::new(),width:100 }
    }
    pub fn width(mut self,width:usize)->Self{self.width=width.saturating_sub(3).clamp(18,160);self}

    pub fn section(&mut self, title: &str, body: &str) {
        self.section_limited(title,body,usize::MAX);
    }
    pub fn section_limited(&mut self,title:&str,body:&str,budget:usize) {
        let plain=report_text(body);
        let styled=if body.contains('\x1b')&&(plain.contains('\x1b')||!body.contains('\n')){body.to_owned()}
            else{compose_text(&plain,self.width.saturating_add(3) as u16,classify(&plain))};
        self.section_styled(title,&styled,budget);
    }
    /// Output already composed by the typed shared table renderer. Do not
    /// strip its cell semantics and attempt to infer columns a second time.
    pub fn section_styled(&mut self,title:&str,styled:&str,budget:usize) {
        let start=self.line;
        let safe=shorten(title,self.width.saturating_sub(3));
        if start==0 {
            let lines=report_layout::headline(&safe,self.width);
            self.text.push_str(&lines.join("\n"));
        }else{
            self.text.push_str("  ");
            self.text.push_str(&Role::Title.paint(&safe));
        }
        self.text.push('\n');
        self.line += 1;

        let rows=styled.trim_end_matches(['\r','\n']).lines().collect::<Vec<_>>();
        let shown=if rows.len()>budget{budget.saturating_sub(1)}else{rows.len()};
        for line in rows.iter().take(shown){
            self.text.push_str(line.trim_end_matches('\r'));self.text.push('\n');self.line+=1;
        }
        if shown<rows.len()&&budget>0 {
            self.text.push_str(&Role::Detail.paint(&format!("{} líneas adicionales",rows.len()-shown)));
            self.text.push('\n');self.line+=1;
        }

        if self.panels.len() < 4 {
            self.panels.push(TerminalPanel {
                start_row: start.min(u16::MAX as usize) as u16,
                rows: (self.line - start).min(u16::MAX as usize) as u16,
            });
        }
        self.text.push('\n');
        self.line += 1;
    }

    pub fn observed_activity(&mut self, label:&str,active:usize,observed:usize) {
        if observed==0 || active>observed{return;}
        let label=format!("{label}: {active}/{observed} intervalos con actividad observada");
        let free=self.width.saturating_sub(display_width(&label)+3);
        self.text.push_str(&Role::Detail.paint(&shorten(&label,self.width)));
        if observed>=2 && free>=16 {
            let ratio=((100.0*active as f32/observed as f32).round()) as u8;
            self.text.push_str("   ");
            self.text.push_str(&background((18,227,ratio)));
            self.text.push_str(&" ".repeat(free.min(24)));
            self.text.push_str(RESET);
        }
        self.text.push('\n');self.line+=1;
    }

    pub fn footer(&mut self, text: &str) {
        self.text.push_str("  ");
        self.text.push_str(LABEL);
        self.text.push_str(&shorten(text,self.width.saturating_sub(2)));
        self.text.push_str(RESET);
        self.text.push('\n');
        self.line += 1;
    }

    pub fn finish(self) -> (String, Vec<TerminalPanel>) {
        (self.text, self.panels)
    }
}

/// Monitors must fit within terminal cells, not pixel width. ANSI escape
/// sequences do not contribute to the visible width.
/// Hard reflow for manuals: preserve spaces and every source character,
/// including URLs and command tokens, even if one token is wider than the viewport.
pub fn reference_lines(text:&str,width:usize)->Vec<String>{
    let width=width.max(2);
    let mut result=Vec::new();
    for raw in text.lines(){
        let expanded=raw.replace('\t',"    ");
        if expanded.is_empty(){result.push(String::new());continue;}
        let mut rest=expanded.as_str();
        while !rest.is_empty(){
            if display_width(rest)<=width{result.push(rest.to_owned());break;}
            let mut used=0usize;
            let mut end=0;
            let mut space=0;
            for (i,ch) in rest.char_indices(){
                let cells=display_width(&ch.to_string());
                if used+cells>width{break;}
                used+=cells;end=i+ch.len_utf8();
                if ch.is_whitespace()&&used>width/2 {space=end;}
            }
            let end=if space>0{space}else{end.max(rest.chars().next().map_or(0,char::len_utf8))};
            result.push(rest[..end].to_owned());
            rest=&rest[end..];
        }
    }
    result
}

pub fn shorten(value: &str, max: usize) -> String {
    if max==0 {return String::new();}
    if display_width(value)<=max {return value.to_owned();}
    let budget=max.saturating_sub(1);
    let mut out=String::new();
    let mut used=0usize;
    for ch in value.chars() {
        let cells=display_width(&ch.to_string());
        if used.saturating_add(cells)>budget{break;}
        out.push(ch);used+=cells;
    }
    out.push('…');
    out
}

#[cfg(test)]
mod monitor_tests {
    use super::*;

    #[test]
    fn metrics_work_for_unrelated_reports_tables_and_streams() {
        for name in ["inventario", "reporte-nuevo"] {
            let body = "PID      CPU%     ESTADO\n431      72.2     ACTIVO\n";
            let report = Formatter::result(name,body,"",100,&[name.into()],OutputMode::Interactive);
            assert!(report.stdout.contains(&format!("{BAD}72.2{RESET}")));
            assert!(report.stdout.contains(&format!("{GOOD}ACTIVO{RESET}")));
            assert_eq!(Formatter::result(name,body,"",100,&[],OutputMode::Machine).stdout,body);
        }
        let mut stream = LiveReport::default();
        stream.line("PID      CPU%     ESTADO");
        assert!(stream.line("431      35.2     ACTIVO").contains(CAUTION));
        assert!(stream.line("431      85.2     ACTIVO").contains(BAD));
        assert!(!stream.line("431      5.2      ACTIVO").contains(BAD));
        stream.line("");
        assert!(stream.line("Pérdida: 10%").contains(BAD));
        assert!(!stream.line("RAM: 90 MiB").contains(BAD));
        assert_eq!(Metric::Cpu.role(32.0,Some(3.0)), Role::Failure);
        assert_eq!(Metric::Cpu.role(8.0,Some(32.0)), Role::Value);
    }

    #[test]
    fn sections_report_real_cell_coordinates_without_character_frames() {
        let mut screen = LiveScreen::new();
        screen.section("RED", "escaneando");
        screen.section("DISPOSITIVOS", "IP  NOMBRE\n10.0.0.3  PC");
        let (text, panels) = screen.finish();
        assert_eq!(panels.len(), 2);
        assert_eq!(panels[0].start_row, 0);
        assert_eq!(panels[0].rows, 2);
        assert_eq!(panels[1].start_row, 3);
        assert_eq!(panels[1].rows, 3);
        assert!(text.contains(ACCENT));
        assert!(!text.contains("┌"));
        assert!(!text.contains("└"));
        assert!(!text.contains("──"));
    }

    #[test]
    fn clipped_display_columns_are_measured_by_characters() {
        assert_eq!(shorten("aaaaaaaaaa", 6), "aaaaa…");
        assert_eq!(shorten("SST", 8), "SST");
    }
}

#[cfg(test)]
mod formatter_contract_tests {
    use super::*;
    #[test]
    fn all_channels_use_one_contract_and_keep_machine_bytes(){
        let native=vec!["future".to_owned()];
        let stdout="DIAGNÓSTICO:\nEstado: OPERATIVO\nNombre: host\n";
        let stderr="Error: detalle del fallo\n";
        let out=Formatter::result("future",stdout,stderr,90,&native,OutputMode::Interactive);
        assert!(out.stdout.contains(HEADING)&&out.stdout.contains(GOOD)&&out.stdout.contains(LABEL));
        assert!(out.stderr.contains(BAD)&&out.stderr.contains("detalle del fallo"));
        for mode in [OutputMode::Machine,OutputMode::Terminal]{
            let raw=Formatter::result("future",stdout,stderr,90,&native,mode);
            assert_eq!(raw.stdout,stdout);assert_eq!(raw.stderr,stderr);
        }
        assert_eq!(Formatter::mode("future --csv",true),OutputMode::Machine);
        assert_eq!(Formatter::mode("future | cat",true),OutputMode::Machine);
        assert_eq!(Formatter::mode("fetch",true),OutputMode::Terminal);
        assert_eq!(Formatter::stream_bytes(b"\xff",false),b"\xff");
    }
    #[test]
    fn human_reports_restyle_legacy_gray_and_preserve_terminal_controls() {
        let data = "\x1b[37mNombre: equipo\x1b[0m\n";
        let commands = vec!["sys".to_owned()];
        let human = Formatter::result("sys info",data,data,100,&commands,OutputMode::Interactive);
        assert!(human.stdout.contains(LABEL) && human.stdout.contains(VALUE));
        assert!(human.stderr.contains(BAD));
        assert!(!human.stdout.contains("\x1b[37m"));
        assert!(Formatter::live(data).contains(LABEL));
        let control = "\x1b[2J\x1b[37mredraw\x1b[0m";
        assert_eq!(Formatter::live(control),control);
        assert_eq!(Formatter::result("sys --csv",data,data,100,&commands,OutputMode::Machine).stdout,data);
        let (r,g,b) = DEFAULT_FOREGROUND;
        assert_eq!(format!("#{r:02X}{g:02X}{b:02X}"), DEFAULT_FOREGROUND_HEX);
    }
    #[test]
    fn typography_and_document_share_roles(){
        let mut d=Document::default();
        d.title("Sistema");d.field("CPU","Intel");d.line(Role::Warning,"Revisar");
        let human=d.render(OutputMode::Interactive);
        assert!(human.contains(HEADING)&&human.contains(LABEL)&&human.contains(CAUTION));
        assert_eq!(d.render(OutputMode::Machine),"Sistema\nCPU: Intel\nRevisar\n");
        assert!(font_pixels(Some(Role::Title),13.,8.,17.)>font_pixels(Some(Role::Label),13.,8.,17.));
        assert!(font_pixels(Some(Role::Title),32.,8.,17.)<=8./0.60);
        for role in [Role::Title,Role::Label,Role::Success,Role::Warning,Role::Optimal]{
            assert_eq!(Role::from_rgb(role.style().rgb),Some(role));
        }
    }
}

#[cfg(test)]
mod component_layout_tests{
    use super::*;
    #[test]
    fn independent_commands_share_field_and_meter_layout(){
        let data="RECURSOS\nCPU: 65%\nRAM: 81%\nNombre: equipo\n";
        for root in ["inventario","diagnostico-nuevo"] {
            let out=Formatter::result(root,data,"",92,&[root.into()],OutputMode::Interactive).stdout;
            assert!(out.contains(&background(metric_marker(Metric::Cpu,65.))));
            assert!(out.contains(&background(metric_marker(Metric::Utilization,81.))));
            assert!(out.contains("65%")&&out.contains("81%")&&out.contains("equipo"));
            assert_eq!(Formatter::result(root,data,"",92,&[],OutputMode::Machine).stdout,data);
        }
        assert!(percent_metric("RAM","81 MiB").is_none());
        assert!(percent_metric("CPU","120%").is_none());
    }
    #[test]
    fn tables_have_actual_backgrounds_and_preserve_statuses(){
        let raw="PID     ESTADO    CPU%\n431     ACTIVO    65\n432     ACTIVO    12\n";
        let out=Formatter::result("inventario",raw,"",85,&["inventario".into()],OutputMode::Interactive).stdout;
        assert!(out.contains(TABLE_HEADER)&&out.contains(TABLE_BAND));
        assert!(out.contains(GOOD)&&out.contains(BAD));
        assert!(out.contains("431")&&out.contains("432"));
    }
}

#[cfg(test)]
mod editorial_reference_tests{
    use super::*;
    #[test]
    fn reference_help_has_aligned_descriptions_without_report_bands(){
        let raw="sys — información\nuso: sys SUBCOMANDO\n\nInformación:\nsys info      resumen\nsys processes [NOMBRE]   listado detallado\n";
        let out=Formatter::result("sys",raw,"",100,&["sys".into()],OutputMode::Interactive).stdout;
        let clean=report_text(&out);
        let x=|word:&str|clean.lines().find_map(|l|l.find(word)).unwrap();
        assert_eq!(x("resumen"),x("listado detallado"));
        // A primary headline reserves transparent native display rows.
        // Help must never acquire filled table/feature panels.
        assert!(out.contains(&background(REPORT_HEADER_RGB)));
        assert!(!out.contains(TABLE_HEADER)&&!out.contains(TABLE_BAND));
        assert!(!out.contains(&background(FEATURE_RGB))&&!out.contains(&background(FEATURE_ALT_RGB)));
    }
    #[test]
    fn live_headings_keep_semantic_title_without_reserving_rows(){
        let line="Haciendo ping a 8.8.8.8 con 32 bytes de datos:";
        let out=Formatter::live_layout(&Formatter::live(line),80);
        assert_eq!(report_text(&out),line);
        assert!(out.contains(HEADING)&&!out.contains("\x1b[48;"));
    }
    #[test]
    fn monitor_cpu_alert_is_scoped_to_its_column(){
        let mut row=String::new();
        monitor_cells(&mut row,&[("431 ",Role::Label),("65.0",Role::Failure),(" firefox.exe",Role::Value)],80,SURFACE);
        assert!(row.contains(&format!("{BAD}65.0{VALUE} firefox.exe")));
    }
}

#[cfg(test)]
mod content_contract{
    use super::*;
    #[test]
    fn same_text_always_has_the_same_presentation(){
        let fixtures=[
            "uso: herramienta [opciones]\nComandos:\nlistar    muestra datos\n",
            "RECURSOS\nCPU: 65%\nNombre: equipo\n",
            "INVENTARIO\nNOMBRE    ESTADO\nEquipo    ACTIVO\n",
            "AUDITORÍA\nEstado: ALERTA\nConteo: Hallazgos: 1 · Críticos: 1\n[CRÍTICO] señal\n",
            "REVISIÓN\n1. ENLACE\nEstado: ACTIVO\nCONCLUSIÓN\nEstado: CORRECTO\n",
            "Operación terminada.\n",
        ];
        for input in fixtures{
            let first=Formatter::result("sys",input,"",100,&["sys".into()],OutputMode::Interactive);
            for name in ["otra-herramienta","net","plugin-desconocido","triage --help"]{
                assert_eq!(Formatter::result(name,input,"",100,&[],OutputMode::Interactive),first);
            }
        }
    }
}

#[cfg(test)]
mod windows_report_regression {
    use super::*;
    #[test]
    fn crlf_reports_have_same_layout_and_reading_eligibility_as_lf() {
        let lf = "Inventario:\nNombre: Equipo\nEstado: Activo\n";
        let a = Formatter::present(lf, "", 80, OutputMode::Interactive);
        let b = Formatter::present(&lf.replace("\n","\r\n"), "", 80, OutputMode::Interactive);
        assert_eq!(a,b);
        assert!(Formatter::readable_result(&b,OutputMode::Interactive));
    }
}

#[cfg(test)]
mod semantic_roles_blue5 {
    use super::*;
    #[test]
    fn account_states_and_lock_flags_are_independent(){
        let style=TableStyle::from_header("USUARIO    ESTADO    BLOQUEADA    COMENTARIO");
        assert_eq!(style.tone(1,"Habilitada"),Some(GOOD));
        assert_eq!(style.tone(1,"Deshabilitada"),Some(LABEL));
        assert_eq!(style.tone(2,"Sí"),Some(BAD));
        assert_eq!(style.tone(2,"No"),Some(GOOD));
        assert_eq!(style.tone(3,"ERROR"),None);
    }
    #[test]
    fn http_help_and_long_syntax_are_reference_layout(){
        let body="NOTSH HTTP — consultas nativas de HTTP.sys\nnotsh http show iplisten    direcciones\nnotsh http show urlacl      reservas\n";
        assert_eq!(classify(body),LayoutKind::Reference);
        let syntax="uso: notsh dns HOST [--type A|AAAA|PTR|CNAME|MX|TXT|SRV|NS|SOA] [--server IP] [--csv|--json]\n";
        let text=compact_help(syntax,44);
        assert!(report_text(&text).lines().all(|l|display_width(l)<=44));
    }
    #[test]
    fn navigation_controls_have_independent_roles_and_no_blank_panels(){
        let page=navigation_page("GUIDE",&["› Sistema    Información del equipo".into()],Some(0),Some((1,2)),"Enter abrir · Q salir",100,25);
        assert!(page.contains(&background(NAV_SELECTED_RGB)));
        assert!(page.contains(&background(NAV_ACTION_RGB)));
        assert!(!page.contains(&background(SELECTED_RGB)));
    }
}

// The radial indicator is permitted only around real module loading scopes.
static MODULE_LOADS:std::sync::atomic::AtomicUsize=std::sync::atomic::AtomicUsize::new(0);
pub(crate) struct ModuleLoad;
impl ModuleLoad{pub(crate) fn begin()->Self{MODULE_LOADS.fetch_add(1,std::sync::atomic::Ordering::Relaxed);Self}}
impl Drop for ModuleLoad{fn drop(&mut self){MODULE_LOADS.fetch_sub(1,std::sync::atomic::Ordering::Relaxed);}}
pub(crate) fn module_loading()->bool{MODULE_LOADS.load(std::sync::atomic::Ordering::Relaxed)>0}
