// SPDX-License-Identifier: MIT
// The constant math rules from styles.css, scoped to the print flow.
// test-type-rust-math.ts compares the rule bodies to keep print in step.
export const MATH_PRINT_CSS = `
.t-math {
  display: inline-block;
  line-height: 1;
  white-space: nowrap;
  hyphens: none; -webkit-hyphens: none;
  text-indent: 0;
  font-family: "STIX Two Math", "Cambria Math", "Latin Modern Math",
               "Iowan Old Style", "Palatino Linotype", Palatino, Georgia, serif;
  font-style: normal; font-weight: normal;
}

.t-body .t-math { text-align: start; }

.t-math .t-mi { font-style: italic; }
.t-math .t-mb { font-weight: 700; }
.t-math .t-mbi { font-weight: 700; font-style: italic; }
.t-math .t-msf { font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif; }
.t-math .t-mtt { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; }
.t-math .t-mop { font-style: normal; }
.t-math .t-mbig { display: inline-block; }

.t-math .t-mtext {
  font-family: "Iowan Old Style", "Palatino Linotype", Palatino, Georgia, serif;
  white-space: pre-wrap;
}
.t-math .t-msp { display: inline-block; }

.t-math .t-mfrac { display: inline-block; text-align: center; }
.t-math .t-mnum, .t-math .t-mden { display: block; }
.t-math .t-mnum { border-bottom: 0 solid currentColor; }

.t-math .t-mss { display: inline-block; text-align: start; }
.t-math .t-mss > .t-msup, .t-math .t-mss > .t-msub { display: block; }
.t-math .t-mside { display: inline-block; }

.t-math .t-mlim { display: inline-block; text-align: center; }
.t-math .t-mlim > span { display: block; }

.t-math .t-msurd {
  display: inline-block; width: .58em; overflow: visible;
  fill: none; stroke: currentColor; stroke-width: .055em;
  stroke-linecap: round; stroke-linejoin: miter;
}
.t-math .t-mrad { display: inline-block; border-top: 0 solid currentColor; }
.t-math .t-mroot { display: inline-block; margin-inline-end: -.32em; }

.t-math .t-mbar { display: inline-block; }
.t-math .t-mbar.t-over { border-top: 0 solid currentColor; }
.t-math .t-mbar.t-under { border-bottom: 0 solid currentColor; }

.t-math .t-macc { position: relative; display: inline-block; }
.t-math .t-maccm {
  position: absolute; inset-inline: 0; text-align: center;
  line-height: 1; pointer-events: none;
}

.t-math .t-mmatrix { display: inline-table; border-collapse: collapse; }
.t-math .t-mrow2 { display: table-row; }
.t-math .t-mcell {
  display: table-cell; padding: var(--t-mpad, .16em) .3em; text-align: center;
}
.t-math .t-mmatrix.t-mleft .t-mcell { text-align: start; padding-inline-end: .7em; }
.t-math .t-mmatrix.t-mleft .t-mcell:last-child { padding-inline-end: .3em; }

.t-math .t-mdelim { display: inline-block; transform-origin: 50% .5em; }

.t-math.t-math-display { display: block; text-align: center; }
.t-body [data-kind="math"] {
  margin: 16px 0; text-align: center; text-indent: 0;
  hyphens: none; -webkit-hyphens: none; font-size: 1.06em;
}

.t-math .t-merr {
  color: var(--bad, #c0392b); font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: .86em; font-style: normal;
}
.t-math-bad { text-decoration: underline dotted var(--bad, #c0392b); text-underline-offset: 4px; }
`;
