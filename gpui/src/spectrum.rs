// Keep the Hann window and twiddle factors across frames.
pub struct Spectrum {
    window:[f32;1024],
    twiddle:[(f32,f32);512],
    pub bins:[f32;42],
}
impl Default for Spectrum {
    fn default()->Self {
        let angle=std::f32::consts::TAU/1024.;
        Self{
            window:std::array::from_fn(|i|0.5-0.5*(angle*i as f32).cos()),
            twiddle:std::array::from_fn(|i|(-angle*i as f32).sin_cos()),
            bins:[0.;42],
        }
    }
}
impl Spectrum {
    pub fn update(&mut self,wave:&[f32],rate:u32){
        if wave.len()!=1024 || rate==0 {self.bins.fill(0.);return}
        let mut data=[(0.,0.);1024];
        for (i,x) in wave.iter().enumerate(){
            data[i.reverse_bits()>>(usize::BITS-10)]=(x*self.window[i],0.);
        }
        for power in 1..=10{
            let size=1<<power;
            for block in data.chunks_exact_mut(size){
                let (left,right)=block.split_at_mut(size/2);
                for (j,(a,b)) in left.iter_mut().zip(right).enumerate(){
                    let (sin,cos)=self.twiddle[j*1024/size];
                    let r=b.0*cos-b.1*sin;
                    let im=b.0*sin+b.1*cos;
                    *b=(a.0-r,a.1-im);
                    *a=(a.0+r,a.1+im);
                }
            }
        }
        let rate=rate as f32;
        let high=(rate/2.).min(16000.);
        let low=(rate/1024.).max(40.).min(high);
        let bound=|i:usize|(low*(high/low).powf(i as f32/42.)*1024./rate).round().clamp(1.,512.) as usize;
        for (i,v) in self.bins.iter_mut().enumerate(){
            let start=bound(i);
            let end=bound(i+1).max(start+1);
            let peak=data[start..end].iter().map(|(r,j)|r*r+j*j).fold(0.,f32::max);
            *v=(1.+20.*(peak.sqrt()/256.).log10()/66.).clamp(0.,1.);
        }
    }
}
#[test]
fn tone_and_silence(){
    let mut s=Spectrum::default();
    let tone:[f32;1024]=std::array::from_fn(|i|(std::f32::consts::TAU*i as f32/32.).sin());
    s.update(&tone,48000);
    assert!(s.bins[24..27].iter().any(|&x|x>0.95));
    s.update(&[0.;1024],48000);
    assert_eq!(s.bins,[0.;42]);
}
