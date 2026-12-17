"""Builds android/app/src/main/assets/dict/{en,pt}.txt from FrequencyWords (see that folder's README).

Usage: python3 -I tools/keyboard-dictionaries.py SOURCE_DIR OUT_DIR
SOURCE_DIR holds en.txt and pt_br.txt (content/2018/<lang>/<lang>_50k.txt).
"""
import re, sys, unicodedata
def fold(w): return ''.join(c for c in unicodedata.normalize('NFD', w) if unicodedata.category(c) != 'Mn').replace("'", "")
def build(src, dst, singles, extra=(), drop=()):
    words = []
    for line in open(src, encoding='utf-8'):
        p = line.split()
        if len(p) != 2: continue
        w, f = p[0].lower(), int(p[1])
        if not re.fullmatch(r"[a-zà-öø-ÿ]+(?:-[a-zà-öø-ÿ]+)?", w): continue
        if len(w) == 1 and w not in singles: continue
        if w in drop: continue
        words.append((w, f))
    best = {}
    for w, f in words:
        k = fold(w)
        if k not in best or best[k][1] < f: best[k] = (w, f)
    out = []
    for w, f in words:
        b = best[fold(w)]
        if b[0] != w and b[1] > f * 50: continue  # unaccented misspelling of a much commoner word
        out.append((w, f))
    top = out[0][1]
    for w, f in extra: out.append((w, f))
    out = out[:40000] if not extra else out[:40000 - len(extra)] + list(extra)
    seen = set()
    with open(dst, 'w', encoding='utf-8') as fh:
        for w, f in out:
            if w in seen: continue
            seen.add(w)
            fh.write(f"{w}\t{f}\n")
    print(dst, len(seen))
contractions = """don't 400000|can't 200000|i'm 600000|it's 600000|that's 300000|won't 80000|isn't 60000|i'll 200000|you're 250000|we're 150000|they're 80000|i've 120000|i'd 80000|didn't 200000|doesn't 80000|couldn't 50000|wouldn't 50000|shouldn't 20000|aren't 30000|wasn't 50000|weren't 15000|haven't 50000|hasn't 15000|let's 120000|he's 150000|she's 80000|what's 150000|there's 100000|who's 30000|you'll 60000|we'll 60000|they'll 20000|you've 50000|we've 40000|they've 15000|you'd 20000|he'd 10000|she'd 5000|we'd 10000|they'd 5000|ain't 15000|y'all 5000|here's 20000|where's 15000|how's 5000|i"""
extra = [(c.split()[0], int(c.split()[1]) * 10) for c in contractions.split('|') if ' ' in c]
build(sys.argv[1]+'/en.txt', sys.argv[2]+'/en.txt', {'a','i'}, extra, {'dont','im','cant','didnt','doesnt','couldnt','wouldnt','isnt','wasnt','arent','havent','hasnt','ive','youre','theyre','thats','whats','lets_','ll','ve','re','didn','doesn','isn','wasn','aren','haven','hasn','couldn','wouldn','shouldn','weren','won','ain'})
build(sys.argv[1]+'/pt_br.txt', sys.argv[2]+'/pt.txt', {'a','e','o','é','à','ó'})
