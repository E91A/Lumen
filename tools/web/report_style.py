STYLE = """
* {box-sizing: border-box}
:root {color-scheme: light; background: #f5f5f3; color: #202225; font: 15px/1.49 system-ui, sans-serif}
body {margin: 0 auto; max-width: 1540px; padding: 2rem clamp(1rem, 3.3vw, 3.5rem) 4rem}
header {display: flex; justify-content: space-between; align-items: center; gap: .75rem; flex-wrap: wrap}
header strong {display: inline-flex; gap: .65rem; align-items: center; font-size: 1.15rem; letter-spacing: -.025em}
header svg {width: 1.7rem; fill: #f45b16}
small, footer, p, time, .metrics {color: #50555d}
h1 {font-weight: 640; font-size: clamp(2.2rem,4vw,3.8rem); margin: 2rem 0 .45rem; line-height: 1.1; letter-spacing: -.045em}
p {margin: 0; max-width: 78ch}
a {color: #144f91; text-underline-offset: .21em}
a:hover {color: #072b5c}
.filters {display: flex; gap: .45rem; flex-wrap: wrap; border-bottom: 1px solid #d5d6d3; padding: 1.45rem 0 1.05rem; margin: 0 0 1.6rem}
label {display: flex; align-items:center; gap: .5rem; cursor: pointer; border: 1px solid #ced0cb; background: #fff; padding: .5rem .85rem; border-radius: 2rem; font-size: .9rem}
label:hover {border-color: #676767}
label:has(:checked) {background: #232529; color: #fff; border-color: #232529}
label:has(:focus-visible), a:focus-visible {outline: 3px solid #f47e45; outline-offset: 3px}
input {position: absolute; width: 1px; height: 1px; opacity: 0}
label b {font-weight: 520; opacity: .8; font-variant-numeric: tabular-nums}
main {display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 370px), 1fr)); gap: 2.1rem 1.4rem}
article {min-width: 0}
article:target {outline: 3px solid #f47e45; outline-offset: 8px; border-radius: 6px}
.shot {display: block; position: relative; overflow: hidden; aspect-ratio: 884/600; border-radius: 9px; background: #25272b; border: 1px solid #202225}
.shot img {position: absolute; top: -11.667%; left: -26.697%; width: 144.797%; height: auto; display: block}
.desktop .shot {aspect-ratio: 1820/996}
.desktop .shot img {top: -1.205%; left: -4.835%; width: 105.495%}
.maximized .shot {aspect-ratio: 1180/716}
.maximized .shot img {top: -1.676%; left: -7.458%; width: 108.475%}
.row {display: flex; align-items: baseline; justify-content: space-between; gap: .5rem; margin: .9rem 0 .25rem}
h2 {font-size: 1.05rem; font-weight: 645; line-height: 1.2; margin: 0; overflow-wrap: anywhere}
.status {color: #135a4a; white-space: nowrap; font-size: .87rem; font-weight: 535}
.partial .status, .other .status {color: #98500b}
.unavailable .status {color: #973532}
.metrics {font-size: .87rem; font-variant-numeric: tabular-nums; overflow-wrap: anywhere}
.address {display:block; white-space: nowrap; overflow:hidden; text-overflow: ellipsis; font-size:.87rem; margin-bottom:.55rem}
nav {display: flex; flex-wrap: wrap; gap:.3rem 1rem; margin-top:.4rem; font-size:.88rem}
.note {font-size:.92rem; color:#373c42; margin-top:.55rem}
.note strong {display:inline-block; font-weight:620; margin-right:.25rem; color:#2f4e67}
.rated-R .note strong {color:#135a4a}
.rated-L .note strong, .rated-S .note strong {color:#914900}
.rated-B .note strong, .rated-E .note strong {color:#92332d}
footer {padding: 1.3rem 0; margin-top: 2rem; border-top: 1px solid #d5d6d3; font-size:.84rem; overflow-wrap:anywhere}
@media print {label {display:none} article {break-inside:avoid} .shot img, .maximized .shot img, .desktop .shot img {position:static; width:100%} .shot, .maximized .shot, .desktop .shot {aspect-ratio:auto}}
"""
