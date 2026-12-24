// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

/** Stores the width of a classic scrollbar in `--sb-w` (0 where bars overlay the content) and sets
 *  `sb-legacy` where the engine's own bar cannot be styled; app.html says what the class does.
 *  Safe to call again: the class is only ever added, and the bar it brings never overlays. */
export function probeScrollbar(): void {
  const root = document.documentElement;
  const probe = document.createElement('div');
  probe.style.cssText = 'position:absolute;top:-100px;width:50px;height:50px;overflow:scroll';
  document.body.appendChild(probe);
  const width = () => probe.offsetWidth - probe.clientWidth;
  const thinIgnored = () => {
    const thin = width();
    probe.style.setProperty('scrollbar-width', 'auto');
    const auto = width();
    probe.style.removeProperty('scrollbar-width');
    return thin === auto;
  };
  // Before the width is stored: the bar of `sb-legacy` has another width than the engine's.
  if (width() > 0 && (!CSS.supports('scrollbar-color', 'auto') || thinIgnored())) root.classList.add('sb-legacy');
  root.style.setProperty('--sb-w', `${width()}px`);
  probe.remove();
}
