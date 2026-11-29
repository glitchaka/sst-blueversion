//! Direct DNS queries over UDP/TCP. No resolver wrappers or external programs.
use anyhow::{Context, Result, ensure};
use crate::core::CommandOutput;
use std::{fmt::Write as _, io::{Read,Write}, net::{IpAddr,Ipv4Addr,Ipv6Addr,SocketAddr,SocketAddrV6,TcpStream,UdpSocket},time::Duration};
use rand_core::{OsRng,RngCore};

#[derive(Debug, serde::Serialize)]
struct Record { owner:String, kind:String, ttl:u32, data:String }

const USAGE:&str="notsh dns HOST|IP [--type A|AAAA|PTR|CNAME|MX|TXT|SRV|NS|SOA] [--server IP] [--csv|--json]\n";
fn kind_name(v:u16)->String{match v {1=>"A",2=>"NS",5=>"CNAME",6=>"SOA",12=>"PTR",15=>"MX",16=>"TXT",28=>"AAAA",33=>"SRV",_=>return format!("TYPE{v}")}.to_owned()}
fn kind(v:&str)->Option<u16>{Some(match v.to_ascii_uppercase().as_str(){"A"=>1,"NS"=>2,"CNAME"=>5,"SOA"=>6,"PTR"=>12,"MX"=>15,"TXT"=>16,"AAAA"=>28,"SRV"=>33,_=>return None})}
fn reverse(ip:IpAddr)->String{match ip{
    IpAddr::V4(ip)=>format!("{}.in-addr.arpa",ip.octets().iter().rev().map(u8::to_string).collect::<Vec<_>>().join(".")),
    IpAddr::V6(ip)=>format!("{}.ip6.arpa",ip.octets().iter().rev().flat_map(|b|[format!("{:x}",b&15),format!("{:x}",b>>4)]).collect::<Vec<_>>().join(".")),
}}
fn u16_at(b:&[u8],p:usize)->Result<u16>{Ok(u16::from_be_bytes(b.get(p..p+2).context("DNS truncado")?.try_into()?))}
fn u32_at(b:&[u8],p:usize)->Result<u32>{Ok(u32::from_be_bytes(b.get(p..p+4).context("DNS truncado")?.try_into()?))}
fn packet(name:&str,kind:u16,id:u16)->Result<Vec<u8>>{
    let mut p=Vec::new();
    for v in [id,0x0100,1,0,0,0]{p.extend(v.to_be_bytes());}
    let name=name.trim_end_matches('.');
    if !name.is_empty(){for label in name.split('.'){
        ensure!(!label.is_empty() && label.len()<=63 && label.is_ascii() && label.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'||b==b'_'),"Etiqueta DNS inválida; use ASCII/punycode");
        p.push(label.len() as u8);p.extend(label.as_bytes());
    }}
    p.push(0);
    ensure!(p.len()<=267,"Nombre DNS demasiado largo");
    p.extend(kind.to_be_bytes());p.extend(1u16.to_be_bytes());
    Ok(p)
}
fn read_name(b:&[u8],pos:&mut usize)->Result<String>{
    let mut labels=Vec::new();
    let mut at=*pos;
    let mut jumped=false;
    let mut visited=std::collections::HashSet::new();
    let mut size=0usize;
    loop {
        ensure!(visited.insert(at)&&visited.len()<=128,"Compresión DNS circular");
        let len=*b.get(at).context("Nombre DNS truncado")?;
        if len==0 {if !jumped{*pos=at+1;}break;}
        if len&0xc0==0xc0{
            let next=*b.get(at+1).context("Puntero DNS truncado")?;
            if !jumped{*pos=at+2;jumped=true;}
            let target=(((len&0x3f)as usize)<<8)|next as usize;
            ensure!(target<at,"Puntero DNS no retrocede");
            at=target;continue;
        }
        ensure!(len<=63,"Etiqueta DNS inválida");
        at+=1;
        let raw=b.get(at..at+len as usize).context("Etiqueta DNS truncada")?;
        labels.push(raw.iter().map(|v|if v.is_ascii_graphic()&&*v!=b'.'&&*v!=b'\\'{(*v as char).to_string()}else{format!("\\{:03}",v)}).collect::<String>());
        size+=len as usize+1;ensure!(size<=254,"Nombre DNS demasiado largo");
        at+=len as usize;
    }
    Ok(if labels.is_empty(){".".into()}else{labels.join(".")})
}
fn record_data(b:&[u8],p:usize,end:usize,k:u16)->Result<String>{
    let raw=b.get(p..end).context("RDATA truncado")?;
    let name_at=|mut at:usize|->Result<(String,usize)>{let name=read_name(b,&mut at)?;ensure!(at<=end,"Nombre fuera de RDATA");Ok((name,at))};
    Ok(match k{
        1=>{ensure!(raw.len()==4,"A inválido");Ipv4Addr::new(raw[0],raw[1],raw[2],raw[3]).to_string()},
        28=>{let bytes:[u8;16]=raw.try_into()?;Ipv6Addr::from(bytes).to_string()},
        2|5|12=>{let (name,at)=name_at(p)?;ensure!(at==end,"RDATA inválido");name},
        15=>{ensure!(raw.len()>=3,"MX inválido");let (name,at)=name_at(p+2)?;ensure!(at==end,"MX inválido");format!("{} {name}",u16_at(b,p)?)},
        33=>{ensure!(raw.len()>=7,"SRV inválido");let(name,at)=name_at(p+6)?;ensure!(at==end,"SRV inválido");format!("{} {} {} {name}",u16_at(b,p)?,u16_at(b,p+2)?,u16_at(b,p+4)?)},
        6=>{let(mname,at)=name_at(p)?;let(rname,at)=name_at(at)?;ensure!(end-at==20,"SOA inválido");format!("{mname} {rname} {} {} {} {} {}",u32_at(b,at)?,u32_at(b,at+4)?,u32_at(b,at+8)?,u32_at(b,at+12)?,u32_at(b,at+16)?)},
        16=>{let mut at=0;let mut values=Vec::new();while at<raw.len(){let n=raw[at]as usize;at+=1;let value=raw.get(at..at+n).context("TXT truncado")?;values.push(String::from_utf8_lossy(value).into_owned());at+=n;}serde_json::to_string(&values)?},
        _=>raw.iter().map(|v|format!("{v:02x}")).collect::<String>(),
    })
}
fn header(b:&[u8],id:u16)->Result<u16>{
    ensure!(b.len()>=12 && u16_at(b,0)?==id,"Respuesta DNS con ID inválido");
    let flags=u16_at(b,2)?;
    ensure!(flags&0x8000!=0 && flags&0x7800==0,"Respuesta DNS inválida");
    Ok(flags)
}
fn parse(b:&[u8],id:u16,requested:&str,k:u16)->Result<Vec<Record>>{
    let flags=header(b,id)?;
    ensure!(flags&0x0200==0,"Respuesta DNS truncada");
    let rcode=flags&15;
    ensure!(rcode==0,"DNS {} (RCODE {rcode})",match rcode{1=>"FORMERR",2=>"SERVFAIL",3=>"NXDOMAIN",4=>"NOTIMP",5=>"REFUSED",_=>"ERROR"});
    ensure!(u16_at(b,4)?==1,"Pregunta DNS inválida");
    let mut p=12;
    let q=read_name(b,&mut p)?;
    ensure!(q.eq_ignore_ascii_case(if requested=="."{"."}else{requested.trim_end_matches('.')})&&u16_at(b,p)?==k&&u16_at(b,p+2)?==1,"Pregunta DNS no coincide");
    p+=4;
    let count=u16_at(b,6)? as usize;
    let mut rows=Vec::new();
    for _ in 0..count{
        let owner=read_name(b,&mut p)?;
        let kind=u16_at(b,p)?;let class=u16_at(b,p+2)?;let ttl=u32_at(b,p+4)?;let len=u16_at(b,p+8)? as usize;
        p+=10;let end=p.checked_add(len).context("RDATA inválido")?;ensure!(end<=b.len(),"RDATA truncado");
        if class==1{rows.push(Record{owner,kind:kind_name(kind),ttl,data:record_data(b,p,end,kind)?});}
        p=end;
    }
    Ok(rows)
}
fn exchange(server:SocketAddr,query:&[u8],id:u16)->Result<Vec<u8>>{
    let timeout=Some(Duration::from_secs(3));
    let sock=UdpSocket::bind(if server.is_ipv4(){"0.0.0.0:0"}else{"[::]:0"})?;
    sock.set_read_timeout(timeout)?;sock.set_write_timeout(timeout)?;sock.connect(server)?;sock.send(query)?;
    let mut buf=vec![0u8;65535];let n=sock.recv(&mut buf)?;buf.truncate(n);
    let flags=header(&buf,id)?;
    if flags&0x0200!=0{
        let mut stream=TcpStream::connect_timeout(&server,Duration::from_secs(3))?;
        stream.set_read_timeout(timeout)?;stream.set_write_timeout(timeout)?;
        stream.write_all(&(query.len()as u16).to_be_bytes())?;stream.write_all(query)?;
        let mut size=[0u8;2];stream.read_exact(&mut size)?;
        buf.resize(u16::from_be_bytes(size)as usize,0);stream.read_exact(&mut buf)?;
    }
    Ok(buf)
}

#[cfg(windows)]
fn system_servers()->Result<Vec<SocketAddr>>{
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetAdaptersAddresses,IP_ADAPTER_ADDRESSES_LH};
    let mut size=15000u32;
    let mut storage=vec![0usize;(size as usize).div_ceil(std::mem::size_of::<usize>())];
    let flags=1|2|4|0x20; // skip unicast/anycast/multicast/friendly names, retain DNS
    let mut status=unsafe{GetAdaptersAddresses(0,flags,std::ptr::null(),storage.as_mut_ptr().cast(),&mut size)};
    for _ in 0..3{
        if status!=111{break;}
        ensure!(size<=16*1024*1024,"GetAdaptersAddresses excede tamaño permitido");
        storage.resize((size as usize).div_ceil(std::mem::size_of::<usize>()),0);
        status=unsafe{GetAdaptersAddresses(0,flags,std::ptr::null(),storage.as_mut_ptr().cast(),&mut size)};
    }
    ensure!(status==0,"GetAdaptersAddresses: Win32 {status}");
    let mut adapter=storage.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    let mut found=Vec::new();
    let mut visited=0;
    while !adapter.is_null(){
        visited+=1;ensure!(visited<65536,"Lista de adaptadores inválida");
        let a=unsafe{&*adapter};
        if a.OperStatus==1{
            let mut dns=a.FirstDnsServerAddress;
            let mut seen=0;
            while !dns.is_null(){
                seen+=1;ensure!(seen<65536,"Lista DNS inválida");
                let d=unsafe{&*dns};let p=d.Address.lpSockaddr;let len=d.Address.iSockaddrLength;
                if !p.is_null()&&len>=2&&len<=128{
                    let bytes=unsafe{std::slice::from_raw_parts(p.cast::<u8>(),len as usize)};
                    let family=u16::from_ne_bytes([bytes[0],bytes[1]]);
                    let addr=match family{
                        2 if len>=16=>Some(SocketAddr::new(IpAddr::V4(Ipv4Addr::new(bytes[4],bytes[5],bytes[6],bytes[7])),53)),
                        23 if len>=28=>{let ip=Ipv6Addr::from(<[u8;16]>::try_from(&bytes[8..24])?);let scope=u32::from_ne_bytes(bytes[24..28].try_into()?);Some(SocketAddr::V6(SocketAddrV6::new(ip,53,0,scope)))},
                        _=>None
                    };
                    if let Some(addr)=addr.filter(|x|!x.ip().is_unspecified()){found.push((if addr.is_ipv4(){a.Ipv4Metric}else{a.Ipv6Metric},addr));}
                }
                dns=d.Next;
            }
        }
        adapter=a.Next;
    }
    found.sort_by_key(|(metric,_)|*metric);
    let mut servers=Vec::new();
    for (_,addr) in found{if !servers.contains(&addr){servers.push(addr);}}
    ensure!(!servers.is_empty(),"No hay servidores DNS en interfaces activas; indique --server IP");
    Ok(servers)
}
#[cfg(not(windows))]
fn system_servers()->Result<Vec<SocketAddr>>{anyhow::bail!("Indique --server IP; la configuración automática requiere Windows")}

pub fn query(args:&[String])->Result<CommandOutput>{
    let(mut name,mut ty,mut server,mut csv,mut json)=(None,None,None,false,false);
    let mut it=args.iter();
    while let Some(a)=it.next(){match a.as_str(){
        "-h"|"--help"=>return Ok(CommandOutput::ok(USAGE)),
        "--type" if ty.is_none()=>ty=Some(it.next().and_then(|s|kind(s)).context("Tipo DNS no admitido")?),
        "--server" if server.is_none()=>{let v=it.next().context("Falta IP del servidor")?;let ip=v.parse::<IpAddr>().context("Servidor debe ser una IP")?;server=Some(SocketAddr::new(ip,53));},
        "--csv" if !csv&&!json=>csv=true,
        "--json" if !csv&&!json=>json=true,
        v if !v.starts_with('-')&&name.is_none()=>name=Some(v.to_owned()),
        _=>return Ok(CommandOutput::error(USAGE,2)),
    }}
    let Some(name)=name else{return Ok(CommandOutput::error(USAGE,2));};
    let ip=name.parse::<IpAddr>().ok();
    let types=if let Some(t)=ty{vec![t]}else if ip.is_some(){vec![12]}else{vec![1,28]};
    let servers=if let Some(s)=server{vec![s]}else{system_servers()?};
    let mut rows=Vec::new();let mut errors=Vec::new();let mut sources=Vec::new();
    for t in types{
        let q=if t==12{ip.map(reverse).unwrap_or_else(||name.clone())}else{name.clone()};
        let id=OsRng.next_u32() as u16;
        let p=packet(&q,t,id)?;
        let mut last=None;
        for s in &servers{
            match exchange(*s,&p,id){
                Ok(b)=>{match parse(&b,id,&q,t){Ok(records)=>{rows.extend(records);sources.push(s.to_string());last=None;break;},Err(e)=>{last=Some(format!("{s}: {e}"));if header(&b,id).is_ok_and(|f|f&15==3){break;}}}},
                Err(e)=>last=Some(format!("{s}: {e}")),
            }
        }
        if let Some(e)=last{errors.push(format!("{}: {e}",kind_name(t)));}
    }
    sources.sort();sources.dedup();
    let mut out=String::new();
    if json {writeln!(out,"{}",serde_json::to_string_pretty(&serde_json::json!({"query":name,"servers":sources,"records":rows,"errors":errors}))?)?;}
    else if csv{
        out.push_str("owner,type,ttl_seconds,data\n");
        for r in &rows{writeln!(out,"{},{},{},{}",crate::support::csv::escape(&r.owner),r.kind,r.ttl,crate::support::csv::escape(&r.data))?;}
    }else{
        writeln!(out,"CONSULTA DNS\nNombre: {name}\nServidor: {}\nRegistros: {}\n",sources.join(", "),rows.len())?;
        let width=rows.iter().map(|r|r.owner.chars().count()).max().unwrap_or(6).max(6);
        writeln!(out,"{:<width$}  {:<6}  {:>10}  DATO","NOMBRE","TIPO","TTL (s)")?;
        for r in &rows{writeln!(out,"{:<width$}  {:<6}  {:>10}  {}",r.owner,r.kind,r.ttl,r.data)?;}
        if rows.is_empty()&&errors.is_empty(){out.push_str("Sin registros para el tipo solicitado.\n");}
    }
    Ok(CommandOutput{stdout:out,stderr:errors.join("\n"),status:if errors.is_empty(){0}else{1}})
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn decode_a_and_ttl(){let mut b=packet("example.org",1,42).unwrap();b[2..4].copy_from_slice(&0x8180u16.to_be_bytes());b[6..8].copy_from_slice(&1u16.to_be_bytes());b.extend([0xc0,0x0c,0,1,0,1,0,0,1,44,0,4,192,0,2,1]);let r=parse(&b,42,"example.org",1).unwrap();assert_eq!(r[0].ttl,300);assert_eq!(r[0].data,"192.0.2.1");}
    #[test]fn pointer_loop_rejected(){assert!(read_name(&[0xc0,0],&mut 0).is_err());}
    #[test]fn reverse_ipv4(){assert_eq!(reverse("192.0.2.1".parse().unwrap()),"1.2.0.192.in-addr.arpa");}
}
