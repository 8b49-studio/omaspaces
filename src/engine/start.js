
let search
window.omaSearch=([name,url])=>{
  search=url
  document.querySelector('input').placeholder='Search '+name+' or enter a URL'
}
window.omaSearch(SEARCH_ENGINE)
document.querySelector('form').onsubmit=e=>{
  e.preventDefault()
  const q=document.querySelector('input').value.trim()
  if(!q)return
  location.href=/^https?:\/\//i.test(q)?q:/^(localhost([:/]|$)|[^\s]+\.[^\s]+)/.test(q)?'https://'+q:search+encodeURIComponent(q)
}
function paint(colors){
  const [bg,panel,fg,accent,hi,sun]=colors
  ;['bg','panel','fg','accent','hi','sun'].forEach((key,i)=>document.body.style.setProperty('--'+key,colors[i]))
  const canvas=document.querySelector('canvas'), ctx=canvas.getContext('2d')
  const w=canvas.width=640,h=canvas.height=Math.round(w*innerHeight/innerWidth)
  let seed=812
  const rand=()=>((seed=seed*16807%2147483647)/2147483647)
  function rect(color,x,y,a,b){ctx.fillStyle=color;ctx.fillRect(Math.floor(x),Math.floor(y),Math.ceil(a),Math.ceil(b))}
  const horizon=Math.floor(h*.72),x0=419,r=Math.min(48,h*.105)
  const sky=ctx.createLinearGradient(0,0,0,horizon)
  sky.addColorStop(0,bg);sky.addColorStop(.52,panel);sky.addColorStop(1,accent)
  rect(sky,0,0,w,h)
  for(let i=0;i<130;i++){
    const x=rand()*w,y=rand()*h*.56
    if(x>150&&x<490&&y>h*.17)continue
    rect(fg+'88',x,y,1,1)
    if(i%11===0){rect(hi,x-1,y,3,1);rect(hi,x,y-1,1,3)}
  }
  for(let y=-r;y<=r;y++){
    const width=Math.sqrt(r*r-y*y)
    if(y<0||Math.floor(y)%5!==0)rect(sun,x0-width,horizon-Math.max(r,h*.10)+y,width*2,1)
  }
  for(let i=0;i<34;i++)rect(hi+'33',rand()*w,h*(.50+rand()*.19),rand()*75,1)
  for(let layer=0;layer<3;layer++){
    const color=[fg+'88',accent,panel][layer]
    let noise=0
    for(let x=0;x<w;x++){
      noise=noise*.93+rand()*1.8-.9
      const d=Math.abs(x-x0)/w
      const ridge=(Math.sin(x*.024+layer*5)+Math.sin(x*.054+4*layer)*.38+Math.sin(x*.111)*.12)
      const y=horizon-h*(.083-layer*.056+d*.23+ridge*.057)+noise
      if(y<horizon)rect(color,x,y,1,horizon-y)
    }
  }
  rect(panel,0,horizon,w,h-horizon)
  for(let i=0;i<1200;i++){
    const depth=rand()**2
    const x=rand()*w,y=horizon+depth*h*.24
    rect(Math.abs(x-x0)<rand()*(15+depth*80)?sun+'ac':accent+'70',x,y,rand()*(3+depth*16),1)
  }
  for(let x=0;x<w;x++){
    const shore=h*(.88-.23*(Math.abs(x-345)/345)**2)+Math.sin(x*.037)*3
    rect(bg,x,shore,1,h)
    if(rand()<.18 && (x<270||x>500)){
      const size=(rand()*47+9)*Math.abs(x-350)/350
      for(let y=0;y<size;y++) {
        const a=Math.floor(y*.13+rand()*1.7)
        rect(bg,x-a,shore-size+y,a*2+1,2)
      }
    }
  }
}
let colors=PALETTE
function recolor(c){colors=c;paint(c)}
onresize=()=>paint(colors)
paint(colors)
