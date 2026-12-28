import React, {useState} from "react";
export default function Settings(props) {
  const [alerts,setAlerts] = useState(props.alerts);
  const [sync,setSync] = useState(props.sync);
  return <main style={{padding:24,background:"#191c24",color:"white"}}>
    <h2>Preferences</h2>
    <style>{'.toggles {display:flex; gap:8px} .toggles button {flex:1;height:44px;border-radius:10px;background:#333743;color:white} .toggles [aria-checked=true]{background:#21534e} @media(max-width:480px){.toggles{flex-direction:column}.toggles button{flex:none}}'}</style>
    <div className="toggles">
      <button id="alerts" role="checkbox" aria-checked={alerts}
        onClick={()=>setAlerts(!alerts)}>Notifications</button>
      <button id="sync" role="checkbox" aria-checked={sync}
        onClick={()=>setSync(!sync)}>Sync changes</button>
    </div>
    {sync && <span id="info" role="status">Sync enabled</span>}
  </main>
}
