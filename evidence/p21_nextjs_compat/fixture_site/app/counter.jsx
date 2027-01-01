'use client';
import { useState, useEffect } from 'react';
export default function Counter() {
  const [count, setCount] = useState(0);
  useEffect(() => {
    window.__HYDRATED__ = (window.__HYDRATED__ || 0) + 1;
    const el = document.getElementById('effect-mark');
    if (el) el.textContent = 'effect-ran';
  }, []);
  return (
    <div>
      <button id="inc-btn" onClick={() => setCount(count + 1)}>inc</button>
      <span id="count">{count}</span>
      <span id="effect-mark">ssr-only</span>
    </div>
  );
}
