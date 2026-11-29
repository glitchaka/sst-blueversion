//! Shared per-process resource sampler for the report and sys top's resource view.
use std::{collections::HashMap,time::{Duration,Instant},fmt::Write};
use anyhow::{Result,Context,ensure};
use sysinfo::{Pid,System};
use crate::{core::{CommandOutput,models::network::{ByteCounters,ConnectionRow},ports::{NetworkProbe,TrafficMonitor,TrafficMonitorFactory}},adapters::windows::{WindowsNetworkProbe,EtwTrafficMonitorFactory}};
pub const USAGE:&str="sys resources [PID|NOMBRE] [--pid PID|--find NOMBRE] [--watch|--csv|--json] [--interval MS]\n--watch: monitor interactivo; c CPU, m RAM, d disco, n red, Enter detalle, q salir.\n";
#[derive(Default)]
pub struct Options{pub filter:Option<String>,pub watch:bool,pub csv:bool,pub json:bool,pub interval:u64}
impl Options{
    pub fn parse(args:&[String])->Result<Self>{
        let mut out=Self{interval:900,..Self::default()};let mut it=args.iter();
        while let Some(a)=it.next(){match a.as_str(){
            "--watch"=>out.watch=true,"--csv"=>out.csv=true,"--json"=>out.json=true,
            "--interval"=>out.interval=it.next().context("Falta intervalo")?.parse()?,
            "--pid"|"--find" if out.filter.is_none()=>{
                let v=it.next().context("Falta filtro")?;
                ensure!(!v.starts_with('-')&&!v.trim().is_empty(),"Filtro inválido");
                if a=="--pid"{let _:u32=v.parse().context("PID inválido")?;}
                out.filter=Some(v.to_owned());
            },
            v if !v.starts_with('-')&&out.filter.is_none()=>out.filter=Some(v.to_owned()),
            _=>anyhow::bail!("Opción inválida: {a}"),
        }}
        ensure!([out.watch,out.csv,out.json].into_iter().filter(|v|*v).count()<=1,"--watch, --csv y --json son excluyentes");
        ensure!((250..=10000).contains(&out.interval),"Intervalo: 250..10000 ms");
        ensure!(!out.watch||out.interval==900,"--watch usa el intervalo del monitor común (900 ms)");
        Ok(out)
    }
}
pub fn matches(system:&System,pid:Pid,query:&str)->bool{
    if let Ok(n)=query.parse::<u32>(){pid.as_u32()==n}else{super::system::process_matches_filter(system,pid,query)}
}
#[derive(Default,Clone,serde::Serialize)]
pub struct Rate{pub read:Option<u64>,pub write:Option<u64>,pub rx:Option<u64>,pub tx:Option<u64>}
impl Rate{
    pub fn disk(&self)->Option<u64>{Some(self.read?.saturating_add(self.write?))}
    pub fn net(&self)->Option<u64>{Some(self.rx?.saturating_add(self.tx?))}
    pub fn disk_total(&self)->u64{self.disk().unwrap_or(0)}
    pub fn net_total(&self)->u64{self.net().unwrap_or(0)}
    pub fn display(v:Option<u64>)->String{v.map(|n|n.to_string()).unwrap_or_else(||"—".into())}
}
type Disk=HashMap<Pid,(u64,u64,u64)>;
fn disks(system:&System)->Disk{
    system.processes().iter().map(|(&pid,p)|{let d=p.disk_usage();(pid,(p.start_time(),d.total_read_bytes,d.total_written_bytes))}).collect()
}
fn rate(a:u64,b:u64,elapsed:f64)->Option<u64>{(b>=a&&elapsed>0.).then(||((b-a)as f64/elapsed).round()as u64)}
pub struct Sampler{
    monitor:Option<Box<dyn TrafficMonitor>>,etw_error:Option<String>,connections_error:Option<String>,
    previous_disk:Disk,previous_net:HashMap<u32,ByteCounters>,at:Instant,
    rates:HashMap<Pid,Rate>,connections:HashMap<u32,Vec<ConnectionRow>>,
}
impl Sampler{
    pub fn new(system:&System)->Self{
        let (monitor,etw_error)=match EtwTrafficMonitorFactory.start(){Ok(v)=>(Some(v),None),Err(e)=>(None,Some(e.to_string()))};
        let previous_net=monitor.as_ref().map(|m|m.snapshot()).unwrap_or_default();
        let mut s=Self{monitor,etw_error,connections_error:None,previous_disk:disks(system),previous_net,at:Instant::now(),rates:HashMap::new(),connections:HashMap::new()};
        s.refresh_connections();s
    }
    fn refresh_connections(&mut self){
        self.connections.clear();
        match WindowsNetworkProbe.connections(){
            Ok(rows)=>{self.connections_error=None;for r in rows{self.connections.entry(r.pid).or_default().push(r);}},
            Err(e)=>self.connections_error=Some(e.to_string()),
        }
    }
    pub fn refresh(&mut self,system:&System){
        let now=Instant::now();let elapsed=now.duration_since(self.at).as_secs_f64();
        let current_disk=disks(system);let current_net=self.monitor.as_ref().map(|m|m.snapshot()).unwrap_or_default();
        self.rates.clear();
        for (&pid,&(start,read,write)) in &current_disk{
            let mut r=Rate::default();
            if let Some(&(old_start,old_r,old_w))=self.previous_disk.get(&pid).filter(|v|v.0==start){
                let _=old_start;r.read=rate(old_r,read,elapsed);r.write=rate(old_w,write,elapsed);
                if self.monitor.is_some(){
                    let a=self.previous_net.get(&pid.as_u32()).copied().unwrap_or_default();
                    let b=current_net.get(&pid.as_u32()).copied().unwrap_or_default();
                    r.rx=rate(a.received,b.received,elapsed);r.tx=rate(a.sent,b.sent,elapsed);
                }
            }
            self.rates.insert(pid,r);
        }
        self.previous_disk=current_disk;self.previous_net=current_net;self.at=now;self.refresh_connections();
    }
    pub fn rate(&self,pid:Pid)->Option<&Rate>{self.rates.get(&pid)}
    pub fn port_summary(&self,pid:Pid)->String{
        if self.connections_error.is_some(){return "No disponible".into();}
        let Some(rows)=self.connections.get(&pid.as_u32())else{return "0".into();};
        let mut ports=rows.iter().map(|r|format!("{} {}",r.protocol,r.local)).collect::<Vec<_>>();
        ports.sort();ports.dedup();
        let shown=ports.iter().take(4).cloned().collect::<Vec<_>>().join(" | ");
        format!("{} conexiones: {}{}",rows.len(),shown,if ports.len()>4{format!(" (+{} endpoints)",ports.len()-4)}else{String::new()})
    }
    pub fn status(&self)->String{
        format!("Red ETW: {}   ·   Conexiones: {}",if self.monitor.is_some(){"activa"}else{"N/D"},if self.connections_error.is_none(){"IP Helper"}else{"N/D"})
    }
}
#[derive(serde::Serialize)]
struct Row{
    pid:u32,name:String,cpu_pct:f32,ram_bytes:u64,rate:Rate,connections:Option<Vec<ConnectionRow>>,
}
pub fn capture(opts:&Options)->Result<CommandOutput>{
    let mut system=System::new_all();system.refresh_all();let mut sampler=Sampler::new(&system);
    std::thread::sleep(Duration::from_millis(opts.interval));system.refresh_all();sampler.refresh(&system);
    let mut rows=Vec::new();
    for(&pid,p)in system.processes(){
        if opts.filter.as_ref().is_some_and(|q|!matches(&system,pid,q)){continue;}
        rows.push(Row{pid:pid.as_u32(),name:p.name().to_string_lossy().into_owned(),cpu_pct:p.cpu_usage(),ram_bytes:p.memory(),rate:sampler.rate(pid).cloned().unwrap_or_default(),connections:if sampler.connections_error.is_none(){Some(sampler.connections.get(&pid.as_u32()).cloned().unwrap_or_default())}else{None}});
    }
    rows.sort_by(|a,b|b.cpu_pct.total_cmp(&a.cpu_pct).then(a.pid.cmp(&b.pid)));
    let mut out=String::new();
    if opts.json{writeln!(out,"{}",serde_json::to_string_pretty(&serde_json::json!({"interval_ms":opts.interval,"etw_error":sampler.etw_error,"connections_error":sampler.connections_error,"processes":rows}))?)?;}
    else if opts.csv{
        out.push_str("pid,name,cpu_pct,ram_bytes,disk_read_bps,disk_write_bps,net_rx_bps,net_tx_bps,connections_json\n");
        for r in &rows{
            let v=|n:Option<u64>|n.map(|x|x.to_string()).unwrap_or_default();
            writeln!(out,"{},{},{:.2},{},{},{},{},{},{}",r.pid,crate::support::csv::escape(&r.name),r.cpu_pct,r.ram_bytes,v(r.rate.read),v(r.rate.write),v(r.rate.rx),v(r.rate.tx),crate::support::csv::escape(&r.connections.as_ref().map(serde_json::to_string).transpose()?.unwrap_or_default()))?;
        }
    }else{
        writeln!(out,"RECURSOS POR PROCESO\nIntervalo: {} ms\n{}\nProcesos: {}\n",opts.interval,sampler.status(),rows.len())?;
        writeln!(out,"{:>7}  {:>7}  {:>10}  {:>12}  {:>12}  {:>6}  PROCESO","PID","CPU %","RAM MiB","DISCO B/s","RED B/s","CONEX.")?;
        for r in &rows{writeln!(out,"{:>7}  {:>7.1}  {:>10.1}  {:>12}  {:>12}  {:>6}  {}",r.pid,r.cpu_pct,r.ram_bytes as f64/1048576.,Rate::display(r.rate.disk()),Rate::display(r.rate.net()),r.connections.as_ref().map(|v|v.len().to_string()).unwrap_or_else(||"—".into()),r.name.replace(['\r','\n']," "))?;}
        if opts.filter.is_some(){for r in &rows{writeln!(out,"\nPID {} — {}\nDisco lectura: {} B/s\nDisco escritura: {} B/s\nRed recepción: {} B/s\nRed envío: {} B/s",r.pid,r.name,Rate::display(r.rate.read),Rate::display(r.rate.write),Rate::display(r.rate.rx),Rate::display(r.rate.tx))?;if let Some(conns)=&r.connections{for c in conns{writeln!(out,"{}  {}  {}  {}",c.protocol,c.local,c.remote,c.state)?;}}}}
    }
    let errors=[sampler.etw_error.map(|e|format!("ETW: {e}")),sampler.connections_error.map(|e|format!("IP Helper: {e}"))].into_iter().flatten().collect::<Vec<_>>();
    let status=if rows.is_empty(){1}else if errors.is_empty(){0}else{1};
    Ok(CommandOutput{stdout:out,stderr:errors.join("\n"),status})
}
