"""Writes the picker mockups p01 (phone, desktop) from _opts.html; p02 is plain HTML. Then run render.mjs."""
import os
os.chdir(os.path.dirname(os.path.abspath(__file__)))
opts = open('_opts.html').read()
foot = '<div class="foot"><div class="btn">Back</div><span class="grow"></span><div class="btn primary">Next</div></div>'
phone = f'''<!DOCTYPE html><html><head><meta charset="utf-8"><link rel="stylesheet" href="picker.css"></head><body>
<div class="sheet"><div class="head"><b>Setup wizard</b><span class="x">✕</span></div><div class="body">{opts}</div>{foot}</div>
<span class="tag">mockup · p01 · 390 x 844 · dashed cyan = new</span></body></html>'''
desk_opts = opts.replace('Standard on this phone', 'Compact here (a mouse), Standard on touch').replace('Preview: Standard', 'Preview: Compact').replace('size-s', 'size-c')
steps = ''.join(f'<li{c}>{n}</li>' for n, c in [('Welcome', ''), ('Size of the controls', ' class="on new"'), ('Name the computer', ''), ('What you image', ''), ('Where you observe', ''), ('Protect it with a password', ''), ('Put it on your phone', ''), ('Done', '')])
desk = f'''<!DOCTYPE html><html><head><meta charset="utf-8"><link rel="stylesheet" href="picker.css"></head><body>
<div class="backdrop"></div><div class="dialog"><ol class="steps">{steps}</ol>
<div class="main"><div class="head"><b>Setup wizard</b><span class="x">✕</span></div><div class="body">{desk_opts}</div>{foot}</div></div>
<span class="tag">mockup · p01 · 1180 x 820 · dashed cyan = new</span></body></html>'''
open('p01-picker-phone.html', 'w').write(phone)
open('p01-picker-desktop.html', 'w').write(desk)
