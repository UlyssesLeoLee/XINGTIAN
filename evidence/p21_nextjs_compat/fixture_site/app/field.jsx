'use client';
import { useState } from 'react';
export default function Field() {
  const [val, setVal] = useState('init');
  return (
    <div>
      <input id="name-input" value={val} onChange={(e) => setVal(e.target.value)} />
      <p id="echo">echo:{val}</p>
    </div>
  );
}
