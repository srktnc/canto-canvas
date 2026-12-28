import React from "react";
export default function Queue({files,open}) {
  return <main style={{display:"grid",gap:10,padding:24,background:"#f4f6fa"}}>
    <h2>Export queue</h2>
    <style>{'button:focus {background:#bed9ff}'}</style>
    {files.map(file=>
      <button key={file} onClick={()=>open(file)}
        style={{height:44,border:"1px solid #ccc",borderRadius:8}}>{file}</button>)}
  </main>
}
