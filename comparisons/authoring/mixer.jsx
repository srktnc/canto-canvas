import React, {useState} from "react";
export default function Mixer(props) {
  const [gain,setGain] = useState(props.gain);
  const [muted,setMuted] = useState(props.muted);
  return <main style={{display:"grid",gap:12,padding:28,background:"#191c24",color:"white"}}>
    <h2>Studio output</h2>
    <label htmlFor="gain">Monitor level</label>
    <input id="gain" type="range" min="0" max="1" step="0.01"
      value={gain} onChange={e=>setGain(Number(e.target.value))}/>
    <span id="reading">Gain {gain}</span>
    <button id="mute" role="switch" aria-checked={muted} onClick={()=>setMuted(!muted)}
      style={{height:40,borderRadius:10,background:muted?"#ba435b":"#333743",color:"white"}}>Mute</button>
    {muted && <span id="status" role="status">Muted</span>}
  </main>
}
