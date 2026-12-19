use super::*;
use gpui::AppContext as _;

#[derive(Clone)]
struct DragTrack(usize);
impl Render for DragTrack {
    fn render(&mut self,_:&mut Window,_:&mut Context<Self>)->impl IntoElement{
        div().p_2().rounded_lg().bg(rgb(0x28262d)).text_color(rgb(0xf4efeb)).child(format!("Move track {}",self.0+1))
    }
}
use gpui::{div,img,svg,point,relative,rgb,rgba,Div,MouseButton,KeyDownEvent,ExternalPaths,
    ObjectFit,BoxShadow,FontWeight,Pixels,canvas};
use std::{rc::Rc,cell::Cell};

const NAV:[(&str,&str,&str);10]=[
    ("home","home","Home"),("history","history","Recently played"),("songs","music","All songs"),
    ("albums","album","Albums"),("artists","artists","Artists"),("genres","genre","Genres"),
    ("folders","folder","Folders"),("favorites","heart","Favorites"),("queue","queue","Queue"),
    ("lists","playlist","Playlists")];

#[derive(Copy,Clone)]
struct Theme{bg:u32,panel:u32,surface:u32,text:u32,sub:u32,accent:u32}
fn row()->Div{div().flex().items_center().gap_2()}
fn col()->Div{div().flex().flex_col().min_w_0()}
fn heading(t:impl Into<String>)->Div{div().font_family("Georgia").text_size(px(25.)).child(t.into())}
fn short(t:&str)->Div{div().truncate().child(t.to_owned())}
fn clock(t:f64)->String{let n=t as u64;format!("{}:{:02}",n/60,n%60)}
fn art(pic:Option<&Picture>,n:f32)->Div{
    let d=row().justify_center().flex_shrink_0().size(px(n)).rounded(px(n*0.04+3.)).bg(rgb(0x302d34)).overflow_hidden();
    if let Some(p)=pic{d.child(img(p.clone()).size_full().object_fit(ObjectFit::Cover))}
    else{d.child(svg().path("music").size(px(n*0.43)).text_color(rgb(0xb5aeb5)))}
}
fn click(cx:&Cx,f:impl Fn(&mut Player,&mut Window,&mut Cx)->Cmd<()>+'static)->Div{
    div().cursor_pointer().hover(|h|h.bg(rgba(0x99999923)))
        .on_mouse_down(MouseButton::Left,cx.listener(move|s,_,w,cx|{
            cx.stop_propagation();
            s.notice.clear();
            if let Err(e)=f(s,w,cx){s.notice=e}
            cx.notify();
        }))
}
fn button(cx:&Cx,label:impl Into<String>,f:impl Fn(&mut Player,&mut Window,&mut Cx)->Cmd<()>+'static)->Div{
    click(cx,f).px_3().py_2().rounded_lg().bg(rgba(0x9696961a)).child(label.into())
}
fn icon(cx:&Cx,key:&'static str,color:u32,f:impl Fn(&mut Player,&mut Window,&mut Cx)->Cmd<()>+'static)->Div{
    click(cx,f).flex().flex_shrink_0().items_center().justify_center().size(px(32.)).rounded_full()
        .child(svg().path(key).size(px(18.)).text_color(rgb(color)))
}
fn slider(cx:&Cx,value:f32,accent:u32,f:impl Fn(&mut Player,f32,&mut Cx)->Cmd<()>+'static)->Div{
    let bounds=Rc::new(Cell::new(Bounds::<Pixels>::default()));
    let hit=bounds.clone();
    div().cursor_pointer().relative().flex_1().h(px(18.)).flex().items_center()
        .child(canvas(move|b,_,_|bounds.set(b),|_,_,_,_|{}).absolute().size_full())
        .child(div().h(px(4.)).w_full().rounded_full().bg(rgba(0x97919755))
            .child(div().h_full().w(relative(value.clamp(0.,1.))).rounded_full().bg(rgb(accent))))
        .on_mouse_down(MouseButton::Left,cx.listener(move|s,e:&gpui::MouseDownEvent,_,cx|{
            let b=hit.get();
            let x=f32::from(e.position.x-b.origin.x)/f32::from(b.size.width).max(1.);
            if let Err(e)=f(s,x.clamp(0.,1.),cx){s.notice=e}
            cx.stop_propagation();
            cx.notify();
        }))
}
impl Player {
    fn theme(&self)->Theme{
        let accent=u32::from_str_radix(self.prefs["accent"].as_str().unwrap_or("").trim_start_matches('#'),16).unwrap_or(0xe4ab68);
        let (bg,panel,surface,text,sub,accent)=match self.prefs["theme"].as_str(){
            Some("aurora")=>(0x0c1614,0x08110f,0x101d19,0xeef3f1,0xa4b3ad,0x8fd8b8),
            Some("amoled")=>(0,0,0x090909,0xf4efeb,0xb5aeb5,accent),
            Some("light")=>(0xf5f1ed,0xede8e4,0xfffaf6,0x282128,0x5e515a,accent),
            _=>(0x151417,0x101013,0x1c1b20,0xf4efeb,0xb5aeb5,accent)
        };
        Theme{bg,panel,surface,text,sub,accent}
    }
    fn fullscreen(&mut self,w:&mut Window){
        self.full=!self.full;
        self.mouse=Instant::now();
        w.toggle_fullscreen();
    }
    fn mini(&mut self,w:&mut Window){
        self.mini=!self.mini;
        w.resize(if self.mini{size(px(480.),px(260.))}else{size(px(1180.),px(780.))});
    }
    fn fav(&self,id:i64,cx:&Cx)->Div{
        let on=self.favorites.contains(&id);
        icon(cx,"heart",if on{self.theme().accent}else{self.theme().sub},move|s,_,cx|{
            favorite(&s.core,id,!on)?;
            if on{s.favorites.remove(&id);}else{s.favorites.insert(id);}
            if s.page.view=="favorites"{s.reload(cx)}
            Ok(())
        })
    }
    fn controls(&self,cx:&Cx)->Div{
        let t=self.theme();
        let active=|yes|if yes{t.accent}else{t.sub};
        let duration=self.track.as_ref().map_or(0.,|x|x.duration);
        let pos=self.queue.position;
        let transport=row().justify_center()
            .child(icon(cx,"shuffle",active(self.queue.shuffle),|s,_,_|{s.queue.shuffle=!s.queue.shuffle;s.queue.reset();s.buffer()}))
            .child(icon(cx,"previous",t.text,|s,_,cx|s.transport("previous",0.,cx)))
            .child(icon(cx,if self.playing{"pause"}else{"play"},0x20140a,|s,_,cx|s.transport("toggle",0.,cx)).size(px(42.)).bg(rgb(t.accent)))
            .child(icon(cx,"next",t.text,|s,_,cx|s.transport("next",0.,cx)))
            .child(icon(cx,if self.queue.repeat=="one"{"repeatone"}else{"repeat"},active(matches!(self.queue.repeat.as_str(),"all"|"one")),|s,_,_|{
                s.queue.repeat=match s.queue.repeat.as_str(){"all"=>"one","one"=>"off",_=>"all"}.into();s.buffer()
            }));
        let seek=row().text_xs().text_color(rgb(t.sub)).child(clock(pos))
            .child(slider(cx,(pos/duration.max(0.1)) as f32,t.accent,move|s,x,cx|s.transport("position",duration*x as f64,cx)))
            .child(format!("-{}",clock(duration-pos)));
        let center=col().flex_1().gap_1().child(transport).child(seek);
        let bar=row().w_full().flex_shrink_0().px_4().h(px(if self.mini{82.}else{96.})).bg(rgb(t.panel));
        if self.full || self.mini{return bar.justify_center().child(center.max_w(px(530.)))}
        let (title,artist)=self.track.as_ref().map(|tr|(tr.title.as_str(),tr.artist.as_str())).unwrap_or(("Nothing playing","Choose music from your library"));
        let left=row().w(relative(0.28)).child(click(cx,|s,_,cx|{s.navigate(Page::new("now"),cx);Ok(())}).flex().items_center().gap_3().flex_1().min_w_0()
            .child(art(self.cover.as_ref(),56.)).child(col().child(short(title).font_weight(FontWeight::SEMIBOLD)).child(short(artist).text_sm().text_color(rgb(t.sub)))))
            .children(self.track.as_ref().map(|tr|self.fav(tr.id,cx)));
        let tools=row().w(relative(0.27)).justify_end()
            .child(icon(cx,"visual",t.sub,|s,_,cx|{s.navigate(Page::new("now"),cx);Ok(())}))
            .child(icon(cx,"queue",t.sub,|s,_,cx|{s.navigate(Page::new("queue"),cx);Ok(())}))
            .child(icon(cx,"speaker",t.sub,|s,_,cx|{s.navigate(Page::new("settings"),cx);Ok(())}))
            .child(icon(cx,if self.muted{"mute"}else{"volume"},t.text,|s,_,_|{s.muted=!s.muted;s.apply()}))
            .child(slider(cx,self.prefs["volume"].as_f64().unwrap_or(0.8) as f32,t.accent,|s,x,cx|s.transport("volume",x as f64,cx)).max_w(px(115.)));
        bar.child(left).child(center).child(tools)
    }
    fn listening(&self,cx:&Cx,width:f32,height:f32)->Div{
        let t=self.theme();
        let mini=self.mini;
        let full=self.full;
        let n=if mini{68.}else if full{(width*0.36).min(height*0.57)}else{(width*0.31).min(height*0.42)};
        let mut sleeve=col().w(px(n)).gap_3().child(art(self.cover.as_ref(),n).shadow(vec![BoxShadow{
            color:rgba((self.tint<<8)|(45+(self.glow*85.) as u32)).into(),offset:point(px(0.),px(5.)),blur_radius:px(n*0.44),spread_radius:px(n*0.05)
        }]));
        if let Some(tr)=&self.track{
            if full{
                sleeve=sleeve.child(short(&tr.title).font_family("Georgia").text_size(px(34.)))
                    .child(short(&tr.artist).text_color(rgb(t.sub)).text_lg());
            }else if !mini && self.prefs["visual"]!="off"{
                sleeve=sleeve.child(self.visual(n));
            }
        }
        let timed=self.lines.last().is_some_and(|l|l.at.is_some());
        let active=self.lines.partition_point(|l|l.at.unwrap_or(0.)<=self.queue.position).saturating_sub(1);
        let radius=if mini{1}else if full{3}else{2};
        let follow=timed && self.follow;
        let mut lines=col().justify_center().gap(if mini{px(4.)}else{px(17.)});
        if self.lines.is_empty(){
            lines=lines.child(if self.track.is_some(){"No lyrics available"}else{"Choose music from your library"});
        }
        for (i,l) in self.lines.iter().enumerate().skip(if follow{active.saturating_sub(radius)}else{0}).take(if follow{radius*2+1}else{usize::MAX}){
            let at=l.at;
            let current=timed && i==active;
            let mut line=click(cx,move|s,_,cx|if let Some(v)=at{s.follow=true;s.transport("position",v,cx)}else{Ok(())})
                .text_size(px(if mini{17.}else if full{(width/46.).clamp(22.,46.)}else{21.}))
                .text_color(rgb(if current{t.text}else{t.sub})).opacity(if current || !timed{1.}else{0.58});
            if current && !l.words.is_empty(){
                line=line.flex().flex_wrap().children(l.words.iter().map(|(at,word)|div().text_color(rgb(if *at<=self.queue.position{t.accent}else{t.text})).child(word.clone())));
            }else{line=line.child(l.text.clone())}
            lines=lines.child(line);
        }
        let mut body=row().relative().flex_1().min_h_0().overflow_hidden().px(px(width*if full{0.08}else{0.03})).gap(px(width*if full{0.07}else{0.04}));
        if full{
            for i in 0..12{
                let alpha=((12-i) as f32*(0.8+self.glow*1.5)) as u32;
                body=body.child(div().absolute().inset(px(width*i as f32*0.008)).border(px(width*0.008+0.5)).border_color(rgba((self.tint<<8)|alpha)));
            }
        }
        let lyrics=div().flex().flex_col().when(follow,|d|d.justify_center()).id(if follow{"following"}else{"lyrics"}).flex_1().min_h_0().max_h_full().overflow_y_scroll()
            .on_scroll_wheel(cx.listener(|s,_,_,cx|{if s.follow{s.follow=false;cx.notify()}}))
            .child(lines);
        let mut right=col().flex_1().h_full().py_3().gap_3();
        if !full && !mini{
            if let Some(tr)=&self.track{
                let id=tr.id;
                right=right.child(div().text_color(rgb(t.accent)).child("Now playing"))
                    .child(short(&tr.title).font_family("Georgia").text_size(px(36.)))
                    .child(short(&tr.artist).text_color(rgb(t.sub)).text_lg())
                    .child(short(&format!("{}  ·  {} Hz  ·  {} bit",tr.codec,tr.sample_rate,tr.bit_depth)))
                    .child(row().flex_wrap().child(div().text_color(rgb(t.accent)).child("Lyrics"))
                        .child(button(cx,"Queue",|s,_,cx|{s.navigate(Page::new("queue"),cx);Ok(())}))
                        .child(button(cx,"Track information",move|s,_,cx|s.edit(id,cx))));
            }
        }
        right=right.child(lyrics);
        let mut actions=row().justify_end();
        if timed && !self.follow{actions=actions.child(button(cx,"Follow playback",|s,_,_|{s.follow=true;Ok(())}));}
        if !full && !mini{
            if let Some(tr)=&self.track{
                let id=tr.id;
                actions=actions.child(button(cx,"Edit lyrics",move|s,_,cx|{s.selected=id;s.preview=None;s.results.clear();s.navigate(Page::new("lyrics"),cx);Ok(())}));
            }
        }
        body.child(sleeve).child(right.child(actions))
    }
    fn visual(&self,n:f32)->Div{
        let mode=self.prefs["visual"].as_str().unwrap_or("bars");
        let mut d=div().relative().w_full().h(px(if mode=="circle"{120.}else{66.}));
        let accent=self.theme().accent;
        let wave=matches!(mode,"wave"|"minimal");
        let count=if wave{self.wave.len().min(128)}else{42};
        for i in 0..count{
            let a=i as f32/count as f32;
            let level=if wave{self.wave[i*self.wave.len()/count]}else{self.spectrum.bins[i]};
            let (x,y,h)=match mode{
                "wave"|"minimal"=>(a*n,30.+level*if mode=="wave"{29.}else{12.},if mode=="wave"{5.}else{2.}),
                "circle"=>{let r=30.+level*24.;let theta=a*std::f32::consts::TAU;(n/2.+theta.cos()*r,57.+theta.sin()*r,5.)}
                "spectrum"=>(a*n,(1.-level)*59.,4.),
                _=>(a*n,(1.-level)*59.,level*59.+2.)
            };
            d=d.child(div().absolute().left(px(x)).top(px(y)).w(px(n/count as f32*0.78)).h(px(h)).rounded_full().bg(rgb(accent)).opacity(if mode=="spectrum"{0.4+level*0.6}else{1.}));
        }
        d
    }

    fn sidebar(&self,cx:&Cx,width:f32)->Div{
        let t=self.theme();
        let mut side=col().p_4().gap_1().text_color(rgb(t.sub))
            .child(row().mb_3().child(img(self.mark.clone()).size(px(34.))).child(div().text_xl().font_weight(FontWeight::BOLD).text_color(rgb(t.text)).child("Aether")));
        for (view,key,title) in NAV{
            if view=="home" || view=="songs"{side=side.child(div().mt_2().text_xs().child(if view=="home"{"Discover"}else{"Library"}))}
            let active=self.page.view==view;
            let color=if active{t.accent}else{t.sub};
            side=side.child(click(cx,move|s,_,cx|{s.navigate(Page::new(view),cx);Ok(())})
                .flex().items_center().gap_2().p_2().rounded_lg().text_color(rgb(color))
                .when(active,|d|d.bg(rgba((color<<8)|24)))
                .child(svg().size(px(17.)).path(key).text_color(rgb(color))).child(title));
        }
        side=side.child(row().justify_between().mt_3().child("Playlists").child(icon(cx,"plus",t.sub,|s,_,_|s.ask("New playlist",""))));
        for p in &self.lists{
            let id=p.id;
            side=side.child(click(cx,move|s,_,cx|s.open_list(id,cx)).p_2().child(short(&p.name)));
        }
        side=side.child(button(cx,"⚙   Settings",|s,_,cx|{s.navigate(Page::new("settings"),cx);Ok(())}).mt_4()).child(div().text_xs().p_2().child("●   Local library"));
        col().w(px(width)).bg(rgb(t.panel)).flex_shrink_0().child(div().id("sidebar").size_full().overflow_y_scroll().child(side))
    }
    fn topbar(&self,cx:&Cx)->Div{
        let t=self.theme();
        row().flex_shrink_0().h(px(66.)).px_4().bg(rgb(t.panel))
            .child(icon(cx,"left",t.sub,|s,_,cx|{s.go(false,cx);Ok(())}))
            .child(icon(cx,"right",t.sub,|s,_,cx|{s.go(true,cx);Ok(())}))
            .child(click(cx,|s,_,_|s.ask("Search","")).flex().flex_1().min_w_0().gap_2().items_center().bg(rgb(t.surface)).rounded_lg().p_2()
                .child(svg().path("search").size(px(16.)).text_color(rgb(t.sub)))
                .child(short(if self.page.search.is_empty(){"Search your library"}else{&self.page.search}).flex_1().text_color(rgb(t.sub)))
                .child(div().text_xs().child("Ctrl K")))
            .child(icon(cx,"expand",t.text,|s,w,_|{s.fullscreen(w);Ok(())}))
            .child(icon(cx,"mini",t.text,|s,w,_|{s.mini(w);Ok(())}))
            .child(icon(cx,"queue",t.text,|s,_,cx|{s.navigate(Page::new("queue"),cx);Ok(())}))
            .child(button(cx,"＋  Add music",|s,_,cx|{s.choose("folders",cx);Ok(())}))
    }
    fn go(&mut self,forward:bool,cx:&mut Cx){
        let (from,to)=if forward{(&mut self.forward,&mut self.back)}else{(&mut self.back,&mut self.forward)};
        if let Some(p)=from.pop(){to.push(std::mem::replace(&mut self.page,p));self.reload(cx)}
    }
    fn open_list(&mut self,id:i64,cx:&mut Cx)->Cmd<()>{
        let name=self.lists.iter().find(|p|p.id==id).ok_or("Playlist unavailable")?.name.clone();
        self.navigate(Page{filter:id.to_string(),title:name,..Page::new("playlist")},cx);
        Ok(())
    }
    fn edit(&mut self,id:i64,cx:&mut Cx)->Cmd<()>{
        self.selected=id;
        self.navigate(Page::new("edit"),cx);
        if self.rows.is_empty(){return Err("Track unavailable".into())}
        Ok(())
    }
    fn home(&self,cx:&Cx,width:f32)->Div{
        let t=self.theme();
        let mut hero=col().relative().overflow_hidden().rounded_xl().flex_shrink_0().h(px(282.)).text_color(rgb(0xf6f0e8))
            .child(img(self.hero.clone()).absolute().size_full().object_fit(ObjectFit::Cover))
            .child(div().absolute().size_full().bg(rgba(0x100c0a48)));
        let first=if self.total==0 {button(cx,"Add music",|s,_,cx|{s.choose("folders",cx);Ok(())})}
            else{button(cx,"Play library",|s,_,cx|{s.play_page(0,cx);Ok(())})};
        hero=hero.child(col().relative().p_8().gap_3().child(heading("Your music\nlibrary").text_size(px(51.)).line_height(px(52.)))
            .child(if self.total>0{format!("{} tracks in your collection",self.total)}else{"Add your music to listen offline".into()})
            .child(row().child(first.bg(rgb(0xf6f0e8)).text_color(rgb(0x1a1714)))
                .child(button(cx,"Open files",|s,_,cx|{s.choose("audio",cx);Ok(())}).bg(rgb(0x24211f)))));
        let mut d=col().gap_4().child(hero);
        let count=if width<740.{3}else{5};
        let n=((width-80.)/count as f32-8.).clamp(76.,210.);
        for (title,view) in [("Recently played","history"),("Recently added albums","albums"),("Recently added tracks","songs")]{
            let mut cards=row().gap_3();
            let tracks=if view=="history"{&self.history}else{&self.rows};
            if view=="albums"{
                if self.groups.is_empty(){continue}
                for g in self.groups.iter().take(count){cards=cards.child(self.group(g,view,n,cx))}
            }else{
                if tracks.is_empty(){continue}
                for (i,tr) in tracks.iter().take(count).enumerate(){
                    cards=cards.child(click(cx,move|s,_,cx|{
                        if view=="history"{s.replace(s.history.iter().map(|t|t.id).collect(),i,cx)}
                        else{s.play_page(i,cx);Ok(())}
                    }).w(px(n)).child(art(self.thumbs.get(&tr.id),n)).child(short(&tr.title).mt_2()).child(short(&tr.artist).text_color(rgb(t.sub))));
                }
            }
            d=d.child(row().justify_between().child(heading(title)).child(button(cx,"View all",move|s,_,cx|{s.navigate(Page::new(view),cx);Ok(())}))).child(cards);
        }
        if self.total==0{
            d=d.child(heading("Browse library")).child(row().flex_wrap().children(NAV[2..8].iter().map(|&(v,_,label)|button(cx,label,move|s,_,cx|{s.navigate(Page::new(v),cx);Ok(())}))));
        }
        d
    }
    fn group(&self,g:&Group,view:&'static str,n:f32,cx:&Cx)->Div{
        let key=g.key.clone();
        let name=if g.name.is_empty(){"Unknown".to_owned()}else{g.name.clone()};
        let title=name.clone();
        click(cx,move|s,_,cx|{s.navigate(Page{title:title.clone(),filter:key.clone(),..Page::new(view)},cx);Ok(())})
            .w(px(n)).child(art(self.thumbs.get(&g.id),n)).child(short(&name).mt_2())
            .child(short(&format!("{}  ·  {} tracks",g.subtitle,g.count)).text_color(rgb(self.theme().sub)))
    }
    fn reorder(&mut self,i:usize,j:Option<usize>,cx:&mut Cx)->Cmd<()>{
        if self.page.view=="playlist"{playlist_order(&self.core,self.page.filter.parse().map_err(error)?,i,j)?;}
        else{
            if i>=self.queue.items.len() || j.is_some_and(|v|v>=self.queue.items.len()){return Err("Queue changed".into())}
            let current=i==self.queue.index && j.is_none();
            self.queue.edit(i,j);
            if current{
                if self.queue.items.is_empty(){self.transport("stop",0.,cx)?;self.track=None;self.old.extend(self.cover.take());self.lines.clear()}
                else{self.start(self.queue.index,0.,!self.playing,cx)?}
            }
            self.buffer()?;
        }
        self.row_index=j.unwrap_or(i.saturating_sub(1));
        self.reload(cx);
        Ok(())
    }
    fn library(&self,cx:&Cx)->Div{
        let t=self.theme();
        let view=self.page.view;
        let title=if self.page.title.is_empty(){NAV.iter().find(|v|v.0==view).map(|v|v.2).unwrap_or(if view=="duplicates"{"Possible duplicates"}else{"Search results"})}else{&self.page.title};
        let mut d=col().gap_2().child(heading(title));
        if view=="lists"{
            d=d.child(row().child(button(cx,"New playlist",|s,_,_|s.ask("New playlist","")))
                .child(button(cx,"Smart playlist",|s,_,_|s.ask("Smart playlist · name | search rule","")))
                .child(button(cx,"Import M3U",|s,_,cx|{s.choose("playlist",cx);Ok(())})));
            for p in &self.lists{
                let id=p.id;
                d=d.child(button(cx,p.name.clone(),move|s,_,cx|s.open_list(id,cx)));
            }
            return d
        }
        if view=="playlist"{
            let id=self.page.filter.parse().unwrap_or(0);
            d=d.child(row().child(button(cx,"Rename",|s,_,_|s.ask("Rename playlist","")))
                .child(button(cx,"Export M3U",move|s,_,cx|{s.work(cx,move|a|export_playlist(a,id),|_,_,_|Ok(()));Ok(())}))
                .child(button(cx,"Delete",|s,_,_|s.ask("Delete playlist · type DELETE",""))));
        }else if view=="queue"{
            d=d.child(row().child(button(cx,"Save as playlist",|s,_,_|s.ask("Save queue","")))
                .child(button(cx,"Clear queue",|s,_,cx|{s.transport("stop",0.,cx)?;s.queue=Queue::default();s.track=None;s.old.extend(s.cover.take());s.lines.clear();s.reload(cx);s.save()})));
        }else if !self.page.grouped(){
            d=d.child(row().flex_wrap().child(button(cx,"Play all",|s,_,cx|{s.play_page(0,cx);Ok(())}).bg(rgb(t.accent)).text_color(rgb(0x20140a)))
                .children(["recent","title","artist","album","duration"].map(|sort|button(cx,sort,move|s,_,cx|{s.page.sort=sort.into();s.page.offset=0;s.reload(cx);Ok(())}))));
        }
        if self.page.grouped(){
            d=d.child(row().flex_wrap().children(self.groups.iter().map(|g|self.group(g,view,145.,cx))));
        }
        for (idx,tr) in self.rows.iter().enumerate(){
            let i=idx+self.page.offset;
            let id=tr.id;
            let mut r=row().h(px(50.)).flex_shrink_0().rounded_lg().hover(|h|h.bg(rgb(t.surface)))
                .child(click(cx,move|s,_,cx|if view=="queue"{s.start(i,0.,false,cx)}else{s.play_page(i,cx);Ok(())})
                    .flex().gap_3().items_center().min_w_0().flex_1().child(art(self.thumbs.get(&id),40.))
                    .child(col().flex_1().child(short(&tr.title).text_color(rgb(if self.track.as_ref().is_some_and(|x|x.id==id){t.accent}else{t.text})))
                        .child(short(&tr.artist).text_sm().text_color(rgb(t.sub))))
                    .child(short(&tr.album).flex_1().text_color(rgb(t.sub))).child(clock(tr.duration)))
                .child(self.fav(id,cx));
            if matches!(view,"playlist"|"queue"){
                r=r.on_drop(cx.listener(move|s,drag:&DragTrack,_,cx|{
                    if drag.0!=i{
                        if let Err(e)=s.reorder(drag.0,Some(i),cx){s.notice=e}
                        cx.notify()
                    }
                })).child(div().id(("move",i)).cursor_pointer().p_2().child("☰")
                    .on_mouse_down(MouseButton::Left,cx.listener(move|s,_,_,cx|{s.row_index=i;cx.notify()}))
                    .on_drag(DragTrack(i),|drag,_,_,cx|cx.new(|_|drag.clone())))
                    .when(i==self.row_index,|r|r.bg(rgb(t.surface)));
                if i>0{r=r.child(button(cx,"↑",move|s,_,cx|s.reorder(i,Some(i-1),cx)))}
                if i+1<self.total{r=r.child(button(cx,"↓",move|s,_,cx|s.reorder(i,Some(i+1),cx)))}
                r=r.child(icon(cx,"close",t.sub,move|s,_,cx|s.reorder(i,None,cx)));
            }else{
                r=r.child(icon(cx,"plus",t.sub,move|s,_,_|{s.queue.insert(id,false);s.buffer()}));
            }
            d=d.child(r.child(icon(cx,"more",t.sub,move|s,_,cx|s.edit(id,cx))));
        }
        let mut pages=row();
        if self.page.offset>0{pages=pages.child(button(cx,"Previous page",|s,_,cx|{s.page.offset=s.page.offset.saturating_sub(150);s.row_index=s.page.offset;s.reload(cx);Ok(())}))}
        if self.page.offset+150<self.total{pages=pages.child(button(cx,"Next page",|s,_,cx|{s.page.offset+=150;s.row_index=s.page.offset;s.reload(cx);Ok(())}))}
        d.child(pages)
    }

    fn ask(&mut self,title:&'static str,value:&str)->Cmd<()>{
        self.cursor=value.len();self.input=Some((title,value.into()));Ok(())
    }
    fn submit(&mut self,cx:&mut Cx)->Cmd<()>{
        let Some((title,text))=self.input.clone()else{return Ok(())};
        let id=self.selected;
        match title{
            "Search"=>self.navigate(Page{search:text,..Page::new("search")},cx),
            "Accent · #RRGGBB"=>{
                if text.len()!=7 || !text.starts_with('#') || !text[1..].bytes().all(|x|x.is_ascii_hexdigit()){return Err("Enter a six-digit hex color".into())}
                self.prefs["accent"]=json!(text);self.apply()?
            }
            "Sleep timer · minutes (0 cancels)"=>{
                let minutes=text.parse::<u64>().map_err(error)?.min(1440);
                self.sleep=(minutes>0).then(||Instant::now()+Duration::from_secs(minutes*60));
            }
            "Save EQ preset"=>{
                if text.trim().is_empty(){return Err("Enter a name".into())}
                self.prefs["presets"][&text]=json!(self.fx);self.apply()?;
            }
            "AutoEq · headphone name"=>{
                let term=text.trim().to_lowercase();
                self.work(cx,move|_|{
                    let index=autoeq_file(None)?;
                    let mut results=vec![];
                    for line in index.lines().filter(|l|l.to_lowercase().contains(&term)){
                        let Some((name,url))=line.strip_prefix("- [").and_then(|l|l.split_once("](./"))else{continue};
                        let Some((url,source))=url.split_once(") by ")else{continue};
                        let parts:Vec<_>=url.split('/').map(|p|percent_encoding::percent_decode_str(p).decode_utf8_lossy().into_owned()).collect();
                        if let Ok(path)=<[String;3]>::try_from(parts){results.push((format!("{name} · {source}"),path))}
                        if results.len()==100{break}
                    }
                    Ok(results)
                },|s,results,cx|{s.profiles=results;s.navigate(Page::new("profiles"),cx);Ok(())});
            }
            "Tags · title | artist | album | album artist | genre | year | track | disc"=>{
                let fields:Vec<_>=text.split('|').map(str::trim).collect();
                let [title,artist,album,aa,genre,year,track,disc]=fields.as_slice()else{return Err("Enter all eight fields separated by |".into())};
                update_tags(&self.core,id,Tags{title:title.to_string(),artist:artist.to_string(),album:album.to_string(),album_artist:aa.to_string(),genre:genre.to_string(),year:year.to_string(),track:track.parse().map_err(error)?,disc:disc.parse().map_err(error)?})?;
                self.changed(id,cx)?;
            }
            "Edit lyrics · Shift+Enter for a new line"=>{save_lyrics(&self.core,id,text)?;self.changed(id,cx)?;}
            "Remove folder · type REMOVE"=>{
                if text!="REMOVE"{return Err("Type REMOVE to confirm".into())}
                self.roots=remove_root(&self.core,self.page.filter.clone())?;
            }
            _=>{
                let existing=self.page.filter.parse().ok();
                let (act,name,rule)=match title{
                    "New playlist"|"Save queue"=>("create",Some(text),None),
                    "Smart playlist · name | search rule"=>{
                        let (name,rule)=text.split_once('|').filter(|(_,r)|!r.trim().is_empty()).ok_or("Enter a name and search rule")?;
                        ("create",Some(name.into()),Some(rule.trim().into()))
                    }
                    "Rename playlist"=>("rename",Some(text),None),
                    "Delete playlist · type DELETE" if text=="DELETE"=>("delete",None,None),
                    _=>return Err("Type DELETE to confirm".into())
                };
                let list=playlist_action(&self.core,act.into(),existing,name,rule,None)?;
                if title=="Save queue"{playlist_action(&self.core,"replace".into(),Some(list),None,None,Some(self.queue.items.clone()))?;}
                self.lists=playlists(&self.core)?;
                if act=="delete"{self.navigate(Page::new("lists"),cx)}else{self.open_list(list,cx)?}
            }
        }
        self.input=None;
        Ok(())
    }
    fn details(&self,cx:&Cx)->Div{
        let id=self.selected;
        let mut d=col().gap_3();
        match self.page.view{
            "edit"=>{
                let Some(tr)=self.rows.first()else{return d};
                let tags=format!("{} | {} | {} | {} | {} | {} | {} | {}",tr.title,tr.artist,tr.album,tr.album_artist,tr.genre,tr.year,tr.track,tr.disc);
                d=d.child(heading(tr.title.clone())).child(tr.path.clone()).child(format!("{} · {} Hz · {} bit · {} kbps",tr.codec,tr.sample_rate,tr.bit_depth,tr.bitrate/1000))
                    .child(row().flex_wrap().child(button(cx,"Play next",move|s,_,_|{s.queue.insert(id,true);s.buffer()}))
                        .child(button(cx,"Add to queue",move|s,_,_|{s.queue.insert(id,false);s.buffer()}))
                        .child(button(cx,"Edit tags",move|s,_,_|s.ask("Tags · title | artist | album | album artist | genre | year | track | disc",&tags)))
                        .child(button(cx,"Choose cover",|s,_,cx|{s.choose("artwork",cx);Ok(())}))
                        .child(button(cx,"Reset cover",move|s,_,cx|{s.artwork(id,None,cx);Ok(())}))
                        .child(button(cx,"Search MusicBrainz",move|s,_,cx|{
                            s.work(cx,move|a|find_metadata(a,id),move|s,m,cx|{
                                if s.selected==id{s.matches=m;s.navigate(Page::new("metadata"),cx)}Ok(())
                            });Ok(())
                        }))).child(heading("Add to playlist"));
                for p in self.lists.iter().filter(|p|p.rule.is_none()){
                    let list=p.id;
                    d=d.child(button(cx,p.name.clone(),move|s,_,_|{
                        playlist_action(&s.core,"append".into(),Some(list),None,None,Some(vec![id]))?;
                        s.notice="Track added".into();Ok(())
                    }));
                }
            }
            "metadata"=>{
                d=d.child(heading("Apply metadata and release artwork"));
                for m in &self.matches{
                    let values=(m.title.clone(),m.artist.clone(),m.album.clone(),m.year.clone(),m.release.clone());
                    d=d.child(button(cx,format!("{} · {} · {} · {}",m.title,m.artist,m.album,m.year),move|s,_,cx|{
                        let (title,artist,album,year,release)=values.clone();
                        s.work(cx,move|a|{
                            let t=get_track(a,id)?;
                            apply_metadata(a,id,Tags{title,artist,album,year,album_artist:t.album_artist,genre:t.genre,disc:t.disc,track:t.track},(!release.is_empty()).then_some(release))
                        },move|s,_,cx|{s.changed(id,cx)?;s.edit(id,cx)});Ok(())
                    }));
                }
            }
            "lyrics"=>{
                d=d.child(heading("Lyrics")).child("Searching sends the title, artist and album to LRCLIB.")
                    .child(row().child(button(cx,"Search LRCLIB",move|s,_,cx|{
                        s.work(cx,move|a|find_lyrics(a,id),move|s,r,_|{
                            if s.selected==id{s.preview=None;s.results=r;if s.results.is_empty(){s.notice="No matches".into()}}Ok(())
                        });Ok(())
                    })).child(button(cx,"Edit lyrics",move|s,_,cx|{
                        s.work(cx,move|a|get_lyrics(a,id),move|s,text,_|if s.selected==id{s.ask("Edit lyrics · Shift+Enter for a new line",&text)}else{Ok(())});Ok(())
                    })));
                if let Some(m)=self.preview.and_then(|i|self.results.get(i)){
                    d=d.child(button(cx,"Save offline",move|s,_,cx|{
                        let m=&s.results[s.preview.unwrap()];
                        save_lyrics(&s.core,id,m.lyrics.clone())?;s.changed(id,cx)?;s.go(false,cx);Ok(())
                    })).child(m.lyrics.clone());
                }
                for (i,m) in self.results.iter().enumerate(){
                    d=d.child(button(cx,format!("Preview   {} · {} · {} · {}",m.title,m.artist,m.album,clock(m.duration)),move|s,_,_|{s.preview=Some(i);Ok(())}));
                }
            }
            _=>{
                d=d.child(heading("AutoEq · select to download and apply"));
                if self.profiles.is_empty(){d=d.child("No matching profiles")}
                for (name,path) in &self.profiles{
                    let path=path.clone();
                    d=d.child(button(cx,name.clone(),move|s,_,cx|{
                        let path=path.clone();
                        s.work(cx,move|_|autoeq_file(Some(path)),|s,text,cx|{model::apo(&text,&mut s.fx)?;s.apply()?;s.go(false,cx);Ok(())});
                        Ok(())
                    }));
                }
            }
        }
        d
    }
    fn settings_view(&self,cx:&Cx)->Div{
        let t=self.theme();
        let mut d=col().gap_3().child(heading("Appearance"));
        for (key,options) in [("theme",&["midnight","aurora","amoled","light"][..]),("visual",&["off","bars","spectrum","wave","circle","minimal"][..])]{
            d=d.child(row().flex_wrap().child(key).children(options.iter().map(|&v|button(cx,v,move|s,_,_|{s.prefs[key]=json!(v);s.apply()})
                .when(self.prefs[key]==v,|e|e.text_color(rgb(t.accent))))));
        }
        d=d.child(row().flex_wrap()
            .child(button(cx,"Custom accent",|s,_,_|s.ask("Accent · #RRGGBB","#")))
            .child(button(cx,format!("Always on top · {}",self.prefs["top"]==true),|s,w,_|{let on=s.prefs["top"]!=true;pin(w,on);s.prefs["top"]=json!(on);s.apply()}))
            .child(button(cx,"Sleep timer",|s,_,_|s.ask("Sleep timer · minutes (0 cancels)","")))
            .child(button(cx,format!("Track alerts · {}",self.prefs["notifications"]==true),|s,_,_|{s.prefs["notifications"]=json!(s.prefs["notifications"]!=true);s.apply()})))
            .child(heading("Audio output")).child(self.output.clone());
        for device in &self.devices{
            let index=device.index;
            let name=format!("{} · {} Hz · {} bit {}",device.name,device.rate,device.depth,if device.hi_res.is_some(){"Hi-Res"}else{""});
            d=d.child(button(cx,name,move|s,_,cx|{s.prefs["device"]=json!(index);s.prefs["rate"]=Value::Null;s.restart(cx)}));
            if self.prefs["device"]==json!(index){
                d=d.child(row().flex_wrap().children(device.rates.iter().map(|&rate|button(cx,format!("{rate} Hz"),move|s,_,cx|{s.prefs["rate"]=json!(rate);s.restart(cx)})
                    .when(self.prefs["rate"]==rate,|d|d.text_color(rgb(t.accent))))));
            }
        }
        d=d.child(heading("Playback and effects"));
        for (key,lo,hi,step) in [("speed",0.5,2.,0.05),("crossfade",0.,8.,0.5),("fade_in",0.,8.,0.5),("fade_out",0.,8.,0.5),("bass",0.,12.,0.5),("width",0.,2.,0.05),("surround",0.,1.,0.05),("balance",-1.,1.,0.05),("preamp",-24.,12.,0.1)]{
            let value=if key=="crossfade"{&self.prefs[key]}else{&self.prefs["fx"][key]};
            let v=value.as_f64().unwrap_or(0.) as f32;
            d=d.child(row().child(div().w(px(175.)).child(format!("{key}   {v:.2}"))).child(slider(cx,(v-lo)/(hi-lo),t.accent,move|s,x,cx|{
                let val=((lo+x*(hi-lo))/step).round()*step;
                if key=="crossfade"{s.prefs[key]=json!(val)}else{
                    let mut fx=json!(s.fx);fx[key]=json!(val);s.fx=serde_json::from_value(fx).map_err(error)?;
                }
                if key=="speed"{s.restart(cx)}else{s.apply()}
            })));
        }
        d=d.child(button(cx,format!("ReplayGain · {}",self.fx.replay_gain),|s,_,_|{s.fx.replay_gain=!s.fx.replay_gain;s.apply()}))
            .child(heading("Equalizer"));
        let mut presets=row().flex_wrap();
        for (name,eq) in [("Flat",[0;10]),("Rock",[5,4,3,0,-1,-1,1,3,4,5]),("Pop",[-1,1,3,4,4,1,0,-1,-1,-1]),("Jazz",[4,3,1,2,-1,-1,0,1,3,4]),("Classical",[4,3,2,1,-1,-1,0,2,3,4]),("Electronic",[5,4,1,0,-2,1,1,2,4,5]),("Bass Boost",[7,5,4,2,0,0,0,0,0,0]),("Vocal",[-2,-1,0,2,4,4,3,1,-1,-2])]{
            presets=presets.child(button(cx,name,move|s,_,_|{s.fx.eq=eq.map(|x|x as f32);s.fx.filters.clear();s.fx.preamp=0.;s.apply()}));
        }
        if let Some(saved)=self.prefs["presets"].as_object(){
            for key in saved.keys(){
                let name=key.clone();
                presets=presets.child(button(cx,key.clone(),move|s,_,_|{
                    let preset:Effects=serde_json::from_value(s.prefs["presets"][&name].clone()).map_err(error)?;
                    s.fx.eq=preset.eq;s.fx.filters=preset.filters;s.fx.preamp=preset.preamp;s.apply()
                }));
            }
        }
        d=d.child(presets).child(row().flex_wrap()
            .child(button(cx,"Save preset",|s,_,_|s.ask("Save EQ preset","")))
            .child(button(cx,"Import Equalizer APO",|s,_,cx|{
                s.work(cx,|_|{
                    let Some(p)=rfd::FileDialog::new().add_filter("Equalizer APO",&["txt"]).pick_file()else{return Ok(None)};
                    if p.metadata().map_err(error)?.len()>500_000{return Err("Preset exceeds 500 KB".into())}
                    std::fs::read_to_string(p).map(Some).map_err(error)
                },|s,text,_|{if let Some(text)=text{model::apo(&text,&mut s.fx)?;s.apply()?}Ok(())});Ok(())
            })).child(button(cx,"Search AutoEq",|s,_,_|s.ask("AutoEq · headphone name",""))));
        for (i,f) in aether::dsp::BANDS.iter().enumerate(){
            let gain=self.fx.eq[i];
            d=d.child(row().child(div().w(px(175.)).child(format!("{f} Hz   {gain:+.1} dB"))).child(slider(cx,(gain+12.)/24.,t.accent,move|s,x,_|{s.fx.eq[i]=(x*240.).round()/10.-12.;s.apply()})));
        }
        d=d.child(heading("Library folders"));
        for path in &self.roots{
            let path=path.clone();
            d=d.child(row().child(short(&path).flex_1()).child(button(cx,"Remove",move|s,_,_|{s.page.filter=path.clone();s.ask("Remove folder · type REMOVE","")})));
        }
        d.child(row().flex_wrap().child(button(cx,"Add folder",|s,_,cx|{s.choose("folders",cx);Ok(())}))
            .child(button(cx,"Rescan",|s,_,_|refresh(&s.core)))
            .child(button(cx,"Possible duplicates",|s,_,cx|{s.navigate(Page::new("duplicates"),cx);Ok(())})))
            .child(heading("Metadata"))
            .child(button(cx,format!("Online provider · {}",self.prefs["metadata"]),|s,_,_|{s.prefs["metadata"]=json!(if s.prefs["metadata"]=="musicbrainz"{"off"}else{"musicbrainz"});s.apply()}))
            .child(heading("Keyboard shortcuts")).child("Search   Ctrl K       Play / pause   Space       Fullscreen   F11")
            .child("Global transport   Ctrl Shift Space / ← / →")
    }
    fn restart(&mut self,cx:&mut Cx)->Cmd<()>{
        self.apply()?;
        self.output.clear();
        if self.running{self.start(self.queue.index,self.queue.position,!self.playing,cx)?}
        Ok(())
    }

    fn key(&mut self,e:&KeyDownEvent,w:&mut Window,cx:&mut Cx)->Cmd<()>{
        let k=&e.keystroke;
        let key=k.key.as_str();
        if let Some((_,buf))=&mut self.input{
            let prev=buf[..self.cursor].char_indices().next_back().map_or(0,|(i,_)|i);
            let next=self.cursor+buf[self.cursor..].chars().next().map_or(0,char::len_utf8);
            let insert=match key{
                "escape"=>{self.input=None;return Ok(())}
                "enter" if k.modifiers.shift=>Some("\n".to_owned()),
                "enter"=>return self.submit(cx),
                "backspace"=>{buf.replace_range(prev..self.cursor,"");self.cursor=prev;None}
                "left"=>{self.cursor=prev;None}
                "right"=>{self.cursor=next;None}
                "home"=>{self.cursor=0;None}
                "end"=>{self.cursor=buf.len();None}
                "v" if k.modifiers.control=>cx.read_from_clipboard().and_then(|item|item.text()),
                "c" if k.modifiers.control=>{cx.write_to_clipboard(gpui::ClipboardItem::new_string(buf.clone()));None}
                "delete" if k.modifiers.control=>{buf.clear();self.cursor=0;None}
                "delete"=>{buf.replace_range(self.cursor..next,"");None}
                "space"=>Some(" ".into()),
                _ if !k.modifiers.control=>k.key_char.clone(),
                _=>None
            };
            if let Some(text)=insert{
                if buf.len()+text.len()>500_000{return Err("Input exceeds 500 KB".into())}
                buf.insert_str(self.cursor,&text);
                self.cursor+=text.len();
            }
            return Ok(())
        }
        match key{
            "escape" if self.full=>self.fullscreen(w),
            "escape" if self.mini=>self.mini(w),
            "escape"=>self.go(false,cx),
            "f11" if !self.mini=>self.fullscreen(w),
            "k" if k.modifiers.control && !self.full && !self.mini=>self.ask("Search","")?,
            "space"=>self.transport("toggle",0.,cx)?,
            "left"|"right" if k.modifiers.control && !k.modifiers.shift=>self.transport(if key=="left"{"previous"}else{"next"},0.,cx)?,
            "left"|"right" if !k.modifiers.control=>self.transport("relative",if key=="left"{-5.}else{5.},cx)?,
            "up"|"down" if k.modifiers.shift && matches!(self.page.view,"playlist"|"queue")=>{
                let i=self.row_index;
                let j=if key=="up"{i.saturating_sub(1)}else{i+1};
                if j!=i && j<self.total{self.reorder(i,Some(j),cx)?}
            }
            "up"|"down"=>self.transport("volume",self.prefs["volume"].as_f64().unwrap_or(0.8)+if key=="up"{0.05}else{-0.05},cx)?,
            _=>()
        }
        Ok(())
    }
}
impl Render for Player {
    fn render(&mut self,w:&mut Window,cx:&mut Cx)->impl IntoElement{
        for p in self.old.drain(..){let _=w.drop_image(p);}
        let t=self.theme();
        let width=f32::from(w.viewport_size().width);
        let height=f32::from(w.viewport_size().height);
        let mut root=col().relative().size_full().bg(rgb(t.bg)).text_color(rgb(t.text)).font_family("Segoe UI").text_size(px(14.))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|s,e,w,cx|{if let Err(e)=s.key(e,w,cx){s.notice=e}cx.notify()}))
            .on_drop(cx.listener(|s,paths:&ExternalPaths,_,cx|{
                let files=paths.paths().iter().filter_map(|p|p.to_str().map(str::to_owned)).collect();
                s.import(files,cx);
            }))
            .on_mouse_move(cx.listener(|s,_,_,cx|{
                if s.full && s.mouse.elapsed().as_secs()>=3{cx.notify()}
                s.mouse=Instant::now();
            }));
        if self.full || self.mini{
            if self.mini{
                root=root.child(row().h(px(36.)).px_3().justify_between()
                    .child(short(self.track.as_ref().map_or("Aether",|x|x.title.as_str())).flex_1())
                    .child(button(cx,if self.prefs["top"]==true{"Unpin"}else{"Pin"},|s,w,_|{let on=s.prefs["top"]!=true;pin(w,on);s.prefs["top"]=json!(on);s.apply()}))
                    .child(icon(cx,"expand",t.text,|s,w,_|{s.mini(w);Ok(())})));
            }
            root=root.child(self.listening(cx,width,height));
            if self.full && (!self.playing || self.mouse.elapsed().as_secs()<3){
                root=root.child(icon(cx,"collapse",t.text,|s,w,_|{s.fullscreen(w);Ok(())}).absolute().right_4().top_4())
                    .child(div().absolute().bottom_0().w_full().child(self.controls(cx)));
            }
        }else{
            let side=if width<960.{182.}else{240.};
            let mut workspace=col().flex_1().h_full().child(self.topbar(cx));
            if self.page.view=="now"{
                workspace=workspace.child(self.listening(cx,width-side,height));
            }else{
                let content=match self.page.view{
                    "home"=>self.home(cx,width-side),
                    "settings"=>self.settings_view(cx),
                    "edit"|"lyrics"|"profiles"|"metadata"=>self.details(cx),
                    _=>self.library(cx),
                };
                workspace=workspace.child(div().id(("page",self.generation as usize)).flex_1().min_h_0().overflow_y_scroll().p_6().child(content));
            }
            root=root.child(row().gap_0().flex_1().min_h_0().child(self.sidebar(cx,side)).child(workspace));
        }
        if !self.full{root=root.child(self.controls(cx))}
        if let Some((title,text))=&self.input{
            root=root.child(row().absolute().size_full().justify_center().bg(rgba(0x000000aa))
                .on_mouse_down(MouseButton::Left,|_,_,cx|cx.stop_propagation())
                .child(col().w(relative(0.7)).p_6().rounded_xl().bg(rgb(t.surface)).gap_4()
                    .child(*title)
                    .child(div().id("editor").max_h(px(270.)).overflow_y_scroll().p_3().bg(rgb(t.panel)).child(format!("{}│{}",&text[..self.cursor],&text[self.cursor..])))
                    .child("Ctrl+V paste   ·   Ctrl+C copy   ·   Ctrl+Delete clear")
                    .child(row().justify_end().child(button(cx,"Cancel",|s,_,_|{s.input=None;Ok(())}))
                        .child(button(cx,"Confirm",|s,_,cx|s.submit(cx)).bg(rgb(t.accent)).text_color(rgb(0x20140a))))));
        }
        if !self.notice.is_empty(){
            root=root.child(button(cx,self.notice.clone(),|s,_,_|{s.notice.clear();Ok(())}).absolute().bottom(px(98.)).right_4().max_w(relative(0.85)).bg(rgb(t.surface)).shadow_lg());
        }
        root
    }
}
