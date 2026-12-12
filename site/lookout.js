// The same landscape is drawn from a fixed seed on each palette change.
function drawLookout(canvas, theme) {
  const palettes = {
    jade: ['#071318','#0b3036','#277b71','#c4d994','#ffb952','#ffec9c',
      '#6e9b78','#3c7971','#20565a','#123c40','#07262d','#05191f','#061216'],
    tokyo: ['#101022','#212256','#74579c','#ff9e90','#ff607f','#ffc697',
      '#ae7398','#805d99','#543f7b','#343060','#232044','#191931','#0c0d19'],
    gruvbox: ['#1b1617','#482936','#ac5841','#f6ad56','#ff8034','#fff0a3',
      '#cc7252','#a6533d','#743f36','#4a2d2b','#2d2120','#1f1919','#141313']
  };
  const [night,sky,air,haze,glow,sun,...ink] = palettes[theme];
  const ctx = canvas.getContext('2d');
  const w = canvas.width, h = canvas.height, water = 257;
  let seed = 849;
  const rand = () => (seed = seed * 16807 % 2147483647) / 2147483647;
  const roll = max => Math.floor(rand() * max);
  function rect(x,y,width,height,color) {
    ctx.fillStyle = color;
    ctx.fillRect(Math.floor(x),Math.floor(y),Math.ceil(width),Math.ceil(height));
  }
  function line(x1,y1,x2,y2,c,thickness=1) {
    const n = Math.max(Math.abs(x2-x1),Math.abs(y2-y1),1);
    for(let i=0;i<=n;i++) rect(x1+(x2-x1)*i/n,y1+(y2-y1)*i/n,thickness,thickness,c);
  }
  function wash(gradient,colors) {
    colors.forEach(([stop,color]) => gradient.addColorStop(stop,color));
    rect(0,0,w,h,gradient);
  }
  wash(ctx.createLinearGradient(0,0,0,water),
       [[0,night],[.34,sky],[.66,air],[.89,haze],[1,glow]]);
  const sx=514, sy=166, radius=43;
  wash(ctx.createRadialGradient(sx,sy,15,sx,sy,193),
       [[0,glow],[.28,glow+'95'],[.58,glow+'30'],[1,glow+'00']]);
  for(let i=0;i<560;i++) {
    const x=roll(w), y=roll(168);
    if(rand() < y/165) continue;
    rect(x,y,1,1,rand()>.85?'#ffedbb':'#d0fff877');
    if(i%35===0) {
      rect(x-1,y,3,1,'#ffecb169');
      rect(x,y-2,1,5,'#ffecb169');
    }
  }
  for(const [x,y,length] of [[432,54,23],[354,113,12],[600,27,15]]) {
    for(let i=0;i<length;i++) {
      ctx.globalAlpha=(1-i/length)*.85;
      rect(x+i,y-i*.54,1,1,sun);
    }
    ctx.globalAlpha=1;
  }
  const disc=ctx.createLinearGradient(0,sy-radius,0,sy+radius);
  disc.addColorStop(0,sun);
  disc.addColorStop(1,glow);
  for(let i=-radius;i<=radius;i++) {
    const half=Math.round(Math.sqrt(radius*radius-i*i));
    rect(sx-half,sy+i,2*half,1,disc);
  }
  // Wisps of cloud break into individual streaks near the sun.
  for(let i=0;i<62;i++) {
    const x=roll(w),y=78+roll(117),length=12+roll(75);
    if(y<148 && Math.abs(x+length/2-sx)<54) continue;
    for(let j=0;j<14;j++) {
      rect(x+roll(length)-length/3,y+roll(6),3+roll(26),1+roll(2),
           j<10?sky+'1a':sun+'23');
    }
  }
  function fir(x,y,height,color,lit=false) {
    const size = Math.floor(height);
    rect(x,y-size,Math.max(1,size/48),size,color);
    for(let j=2;j<size*.92;j+=1+roll(2)) {
      const reach=(.45+rand()*.65)*j*.23;
      const top=y-size+j;
      for(let d=-1;d<=1;d+=2) {
        const len=Math.max(1,reach*(.6+rand()*.5));
        for(let a=0;a<len;a++) {
          const dy=top+a*.5+roll(2);
          rect(x+a*d,dy,1,1+roll(1+j*.09),color);
          if(lit && d<0 && rand()<.32) rect(x+a*d,dy,1,1,ink[3]);
        }
      }
    }
  }
  function ridge(points,layer,trees=0) {
    let terrain=0;
    for(let i=1;i<points.length;i++) {
      const [x0,y0]=points[i-1], [x1,y1]=points[i];
      for(let x=x0;x<x1;x++) {
        terrain=terrain*.88+(rand()-.49)*2.6;
        const y=Math.round(y0+(y1-y0)*(x-x0)/(x1-x0)+terrain);
        rect(x,y,1,water-y+1,ink[layer]);
        if(trees && rand()<.6) fir(x,y+3,4+roll(trees),ink[layer]);
        if(!trees && y1<y0) {
          const lit=Math.min(x-x0,Math.abs(y-y0)*.35,water-y);
          rect(x,y,1,lit,sun+'37');
          if(rand()<.38) line(x,y,x-5,y+5+roll(10),sun+'43');
        }
      }
    }
  }
  ridge([[0,189],[243,188],[300,136],[351,176],[390,144],[403,151],[447,128],[476,163],[491,158],[535,196],[580,143],[633,180],[720,101]],0);
  ridge([[0,174],[247,156],[316,194],[342,169],[375,191],[428,160],[476,203],[544,187],[572,160],[597,173],[680,109],[720,136]],1);
  ridge([[0,155],[280,205],[341,187],[384,212],[423,199],[473,220],[510,228],[582,196],[630,203],[720,167]],2,4);
  ridge([[0,175],[265,167],[319,198],[359,205],[409,227],[454,235],[480,248],[537,248],[587,221],[636,209],[720,137]],3,8);
  rect(0,244,w,14,ink[3]);
  const lake = ctx.createLinearGradient(0,water-12,0,h);
  lake.addColorStop(0,ink[2]);lake.addColorStop(.35,ink[3]);lake.addColorStop(1,ink[5]);
  rect(0,water-12,w,h-water+12,lake);
  for(let i=0;i<1600;i++) {
    const x=roll(w), y=245+roll(82);
    const shine=Math.abs(x-sx)<roll(23+(y-245)/2);
    ctx.globalAlpha=rand()*(shine ? .92 : .28)*(1-(y-245)/94);
    rect(x,y,2+roll(shine?16:31),1,shine?sun:haze);
  }
  ctx.globalAlpha=1;
  function shore(points,layer) {
    for(let i=1;i<points.length;i++) {
      const [a,b]=points[i-1], [c,d]=points[i];
      for(let x=a;x<c;x++) {
        let y=b+(d-b)*(x-a)/(c-a)+roll(3);
        rect(x,y,1,h-y,ink[layer]);
        if(rand()<.32) fir(x,y+3,3+roll(7),ink[layer]);
      }
    }
  }
  // West shore and its reflection.
  ridge([[0,165],[185,193],[268,210],[337,233],[377,248],[418,257]],4,16);
  for(let x=0;x<413;x++) rect(x,254,1,3+roll(6),ink[4]);
  shore([[0,145],[152,217],[241,239],[317,267],[384,295],[472,334],[490,h]],5);
  for(let x=0;x<390;x+=4) fir(x,205+x*.24,12+roll(58)*(1-x/430),ink[5]);
  // The illuminated fire lookout.
  const dark=ink[5], beam=ink[4], light='#ffce6b';
  function pole(x,y) {
    rect(x,y,2,43,dark); rect(x-4,y+2,11,2,dark);
    for(let j=0;j<3;j++) rect(x-3+4*j,y,1,3,dark);
  }
  pole(666,135);
  for(let b=0;b<2;b++) {
    for(let i=0;i<68;i++) rect(600+i,121+b*2+i*.23+Math.sin(i/68*Math.PI)*9,1,1,dark);
    for(let i=0;i<55;i++) rect(666+i,135+b*2-i*.4+Math.sin(i/60*Math.PI)*7,1,1,dark);
  }
  for(let x of [577,599]) {
    const lean = x===577?-6:6;
    line(x,125,x+lean,210,dark,3);
    line(x+5,125,x+5+lean,210,beam,2);
  }
  for(let j=0;j<3;j++) {
    const y=131+j*25, start=577-j*2,end=600+j*2;
    line(start,y,end+2,y+25,dark,2);
    line(end,y,start-2,y+25,dark,2);
    rect(start-1,y,end-start+4,2,dark);
    const top=126+j*25;
    const left=558-j*2;
    const from=j===1 ? left : left+19, to=j===1 ? left+19 : left;
    for(let k=0;k<12;k++) {
      const x=from+(to-from)*k/12;
      rect(x,top+k*2,3,1,dark);
      rect(x,top+k*2-5,1,6,dark);
    }
    line(from,top-5,to,top+19,dark);
    line(from,top+1,to,top+25,dark,2);
    rect(left-1,top+24,26,2,dark);
  }
  rect(570,103,38,21,dark);
  rect(570,107,37,8,glow);
  rect(571,107,23,7,light);
  rect(573,108,11,5,'#fff5b0');
  for(let x=570;x<609;x+=6) rect(x,106,1,11,dark);
  rect(593,105,2,17,dark);
  rect(573,116,19,4,beam);
  rect(563,123,52,4,dark);
  rect(565,127,45,2,beam);
  rect(563,116,52,1,dark);
  for(let x=563;x<=615;x+=4) rect(x,116,1,8,dark);
  for(let j=0;j<9;j++) rect(586-j*2.7,95+j,7+j*5.2,1,dark);
  rect(563,103,52,2,dark);rect(564,105,49,1,ink[3]);
  rect(599,83,1,17,dark); rect(575,71,1,30,dark);
  rect(572,84,7,1,dark); rect(573,76,5,1,dark);
  line(575,82,565,104,dark);line(575,80,585,97,dark);
  rect(574,70,3,3,'#ea7544');rect(575,70,1,2,sun);
  const lamp=ctx.createRadialGradient(581,111,0,581,111,31);
  lamp.addColorStop(0,'#ffb44152');lamp.addColorStop(1,'#ff9e3300');
  rect(550,80,62,62,lamp);
  ridge([[532,257],[559,248],[585,237],[615,241],[684,197],[720,180]],4,9);
  shore([[541,268],[555,242],[572,224],[574,201],[601,196],[610,203],[635,190],[669,175],[720,177]],5);
  for(let x=538;x<627;x+=5) fir(x,251-(x-538)*.54,10+roll(22),dark);
  for(let x=617;x<720;x+=4) fir(x,208-(x-617)*.31,23+roll(44),dark);
  for(const [x,y,s] of [[627,225,95],[649,210,69],[698,200,125],[715,185,143],[552,255,86],[543,254,51],[570,241,60],[376,287,74],[350,286,93]]) fir(x,y,s,dark,true);
  shore([[0,166],[178,260],[311,283],[406,313],[459,340],[502,340],[563,285],[614,270],[645,214],[720,225]],6);
  for(let x=0;x<340;x+=6) fir(x,202+x*.33-7,35+roll(96),ink[6]);
  for(let x=567;x<720;x+=7) fir(x,300-(x-567)*.42,24+roll(62),ink[6]);
  for(const [x,y,s] of [[716,256,206],[676,256,148],[645,282,113],[607,296,90],[342,313,78],[240,296,122],[117,268,163],[15,265,231]]) fir(x,y,s,ink[6]);
}
