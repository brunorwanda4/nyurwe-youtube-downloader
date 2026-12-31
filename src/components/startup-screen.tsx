"use client";

import { Scene } from "./scene";

export function StartupScreen() {
  return (
    <div className="startup-screen">
      <Scene />
      <div className="forest-backdrop" aria-hidden="true" />
      <div className="startup-content">
        <span className="startup-mark">
          <img src="/logo.png" alt="Forest Download logo" className="size-11 object-contain" />
        </span>
        <strong className="startup-wordmark">Nyurwe</strong>
        <p>Waking the forest</p>
        <span className="startup-progress" aria-label="Loading"><span /></span>
      </div>
      <span className="startup-footnote">PRIVATE • LOCAL • YOURS</span>
    </div>
  );
}
