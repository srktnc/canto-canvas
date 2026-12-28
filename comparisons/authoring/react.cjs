const assert=require('node:assert/strict');
const fs=require('node:fs');
const {JSDOM}=require('jsdom');
const {transformSync}=require('esbuild');
const dom=new JSDOM('<div id="root"></div>');
global.window=dom.window;
global.document=window.document;
global.IS_REACT_ACT_ENVIRONMENT=true;
const React=require('react');
const {createRoot}=require('react-dom/client');
const root=createRoot(document.querySelector('#root'));
const id=name=>document.getElementById(name);
const click=el=>React.act(()=>el.click());
for(const name of ['mixer','queue','settings']){
    const props=JSON.parse(fs.readFileSync('recipes/'+name+'/view.props.json'));
    const code=transformSync(fs.readFileSync('comparisons/authoring/'+name+'.jsx','utf8'),{loader:'jsx',format:'cjs'}).code;
    const fixture={exports:{}};
    new Function('require','module',code)(require,fixture);
    let opened;
    React.act(()=>root.render(React.createElement(fixture.exports.default,{...props,open:f=>opened=f})));
    if(name==='mixer'){
        assert.equal(id('status'),null);
        React.act(()=>{
            Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype,'value').set.call(id('gain'),'0.75');
            id('gain').dispatchEvent(new window.Event('input',{bubbles:true}));
        });
        assert.equal(id('reading').textContent,'Gain 0.75');
        click(id('mute'));assert.equal(id('status').textContent,'Muted');
        click(id('mute'));assert.equal(id('status'),null);
    }else if(name==='queue'){
        click(document.querySelectorAll('button')[1]);
        assert.equal(opened,'Artwork.png');
    }else{
        click(id('alerts'));assert.equal(id('alerts').getAttribute('aria-checked'),'true');
        click(id('sync'));assert.equal(id('info'),null);
    }
    console.log('React',name,'passed');
}
