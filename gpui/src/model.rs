use super::*;
use rand::seq::SliceRandom;
use serde::Deserialize;
use aether::dsp::{EqFilter, FilterKind, BANDS};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Queue {
    pub items: Vec<i64>,
    pub index: usize,
    pub repeat: String,
    pub shuffle: bool,
    pub position: f64,
    #[serde(skip)]
    order: Vec<usize>,
}

impl Queue {
    pub fn reset(&mut self) {
        self.order.clear();
        if self.shuffle {
            self.order.extend((0..self.items.len()).filter(|i| *i != self.index));
            self.order.shuffle(&mut rand::rng());
        }
    }

    pub fn next(&mut self, automatic: bool) -> Option<usize> {
        if self.items.is_empty() { return None }
        if automatic && self.repeat == "one" { return Some(self.index) }
        if self.shuffle {
            if self.order.is_empty() && self.repeat == "all" { self.reset(); }
            return self.order.last().copied().or_else(|| (self.repeat=="all").then_some(0))
        }
        if self.index + 1 < self.items.len() { Some(self.index+1) }
        else { (self.repeat=="all").then_some(0) }
    }

    pub fn select(&mut self, i: usize) {
        self.index=i;
        self.order.retain(|j| *j!=i);
        self.position=0.;
    }

    pub fn insert(&mut self, id:i64, next:bool) {
        let i=if next { (self.index+1).min(self.items.len()) } else {self.items.len()};
        self.items.insert(i,id);
        self.reset();
        if next && self.shuffle && i!=self.index {
            self.order.retain(|j| *j!=i);
            self.order.push(i);
        }
    }

    pub fn edit(&mut self, i:usize, to:Option<usize>) {
        let id=self.items.remove(i);
        if let Some(j)=to {
            self.items.insert(j,id);
            if self.index==i { self.index=j }
            else if i<self.index && j>=self.index { self.index-=1 }
            else if i>self.index && j<=self.index { self.index+=1 }
        } else if i<self.index || self.index>=self.items.len() {
            self.index=self.index.saturating_sub(1);
        }
        self.reset();
    }
}

pub struct Line {
    pub at: Option<f64>,
    pub text: String,
    pub words: Vec<(f64,String)>,
}
fn stamp(t:&str)->Option<f64>{
    let (m,s)=t.split_once(':')?;
    let s=s.replace(':',".").parse::<f64>().ok()?;
    (0.0..60.0).contains(&s).then_some(m.parse::<u32>().ok()? as f64*60.+s)
}
pub fn parse(text:&str)->Vec<Line>{
    let mut lines=Vec::new();
    let mut offset=0.;
    let mut remaining=500_000usize;
    for raw in text.lines() {
        let mut body=raw.trim();
        let mut times=vec![];
        while let Some((tag,tail))=body.strip_prefix('[').and_then(|s|s.split_once(']')) {
            if let Some(t)=stamp(tag) { times.push(t) }
            else if let Some(ms)=tag.strip_prefix("offset:") {offset=ms.parse::<i32>().unwrap_or(0) as f64/1000.;}
            else if !tag.contains(':') { break }
            body=tail;
        }
        if body.trim().is_empty() && times.is_empty(){continue}
        let mut words=vec![];
        let mut plain=String::new();
        for part in body.split_inclusive('>') {
            if let Some((before,t))=part.strip_suffix('>').and_then(|s|s.rsplit_once('<')).filter(|(_,t)|stamp(t).is_some()){
                plain.push_str(before);
                if let Some((_,word))=words.last_mut() { String::push_str(word,before); }
                else if !before.is_empty(){words.push((times.first().copied().unwrap_or(0.),before.into()))}
                words.push((stamp(t).unwrap(),String::new()));
            }else{
                plain.push_str(part);
                if let Some((_,word))=words.last_mut(){word.push_str(part)}
            }
        }
        if times.is_empty(){lines.push(Line{at:None,text:plain,words})}
        else {
            let origin=times[0];
            for t in times {
                let Some(left)=remaining.checked_sub(body.len()+1) else {break};
                remaining=left;
                let words=words.iter().map(|(at,w)|((at-origin+t).max(t),w.clone())).collect();
                lines.push(Line{at:Some(t),text:plain.clone(),words})
            }
        }
    }
    if lines.iter().any(|l|l.at.is_some()){lines.retain(|l|l.at.is_some())}
    for l in &mut lines {
        if let Some(t)=&mut l.at {*t=(*t+offset).max(0.)}
        for (t,_) in &mut l.words {*t=(*t+offset).max(0.)}
    }
    lines.sort_by(|a,b|a.at.partial_cmp(&b.at).unwrap());
    lines
}

pub fn apo(text:&str, fx:&mut Effects)->Cmd<()>{
    let bad="Invalid Equalizer APO profile";
    let num=|s:&str,lo:f32,hi:f32|s.parse::<f32>().ok().filter(|x|(lo..=hi).contains(x)).ok_or(bad);
    let mut filters=vec![];
    let mut amp=None;
    let mut graph=vec![];
    for raw in text.trim_start_matches('\u{feff}').lines(){
        let line=raw.split('#').next().unwrap().trim().to_ascii_lowercase();
        if line.is_empty(){continue}
        let (key,body)=line.split_once(':').ok_or(bad)?;
        let parts:Vec<_>=body.split_whitespace().collect();
        match key {
            "preamp" if amp.is_none() && parts.len()==2 && parts[1]=="db"=>amp=Some(num(parts[0],-24.,12.)?),
            "graphiceq" if graph.is_empty()=>{
                for p in body.trim().trim_end_matches(';').split(';'){
                    let pair:Vec<_>=p.split_whitespace().collect();
                    if pair.len()!=2{return Err(bad.into())}
                    graph.push((num(pair[0],1.,96000.)?,num(pair[1],-60.,30.)?));
                }
                graph.sort_by(|a,b|a.0.total_cmp(&b.0));
                if graph.len()<2 || graph.windows(2).any(|p|p[0].0==p[1].0){return Err(bad.into())}
            }
            k if k.starts_with("filter")=>{
                if parts.first()==Some(&"off"){continue}
                let ["on",kind,"fc",hz,"hz","gain",db,"db",rest @ ..]=parts.as_slice() else{return Err(bad.into())};
                let kind=match *kind {"pk"=>FilterKind::Peak,"ls"|"lsc"=>FilterKind::LowShelf,"hs"|"hsc"=>FilterKind::HighShelf,_=>return Err(bad.into())};
                let q=match rest {["q",v]=>num(v,0.1,20.)?, [] if !matches!(kind,FilterKind::Peak)=>std::f32::consts::FRAC_1_SQRT_2,_=>return Err(bad.into())};
                if filters.len()==32{return Err(bad.into())}
                filters.push(EqFilter{kind,frequency:num(hz,10.,24000.)?,gain:num(db,-30.,30.)?,q});
            }
            _=>return Err(bad.into())
        }
    }
    if graph.is_empty()==filters.is_empty(){return Err(bad.into())}
    fx.eq=BANDS.map(|f|{
        if graph.is_empty(){return 0.}
        let i=graph.partition_point(|p|p.0<=f);
        let (a,x)=graph[i.saturating_sub(1)];
        let (b,y)=graph[i.min(graph.len()-1)];
        (if a==b{x}else{x+(y-x)*(f/a).ln()/(b/a).ln()}).clamp(-12.,12.)
    });
    fx.filters=filters;
    fx.preamp=amp.unwrap_or_else(||-fx.eq.iter().copied().fold(0.,f32::max));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transitions(){
        let mut q=Queue{items:vec![5,8,9],index:1,..Default::default()};
        q.edit(0,Some(2));
        assert_eq!(q.items[q.index],8);
        q.shuffle=true;
        q.insert(7,true);
        assert_eq!(q.next(true),Some(1));
        q.repeat="one".into();
        assert_eq!(q.next(true),Some(0));
    }
    #[test]
    fn words_and_offset(){
        let l=parse("[00:03][00:04]<00:03>one <00:03.5>two\n[offset:-250]");
        assert_eq!(l[1].at,Some(3.75));
        assert_eq!(l[0].words[1].0,3.25);
        assert_eq!(l[0].text,"one two");
        assert_eq!(l[1].words[1].0,4.25);
        assert_eq!(stamp("02:04:50"),Some(124.5));
    }
    #[test]
    fn preset(){
        let mut fx=Effects::default();
        apo("GraphicEQ: 31.25 2; 125 6",&mut fx).unwrap();
        assert_eq!(fx.eq[1],4.);
        assert!(apo("Filter 1: ON PK Fc 500 Hz Gain NaN dB Q 1",&mut fx).is_err());
        assert_eq!(fx.preamp,-6.);
    }
}
