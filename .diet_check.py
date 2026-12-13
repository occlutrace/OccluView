import sys, os, glob

def code_tokens(s):
    out = []
    i = 0
    n = len(s)
    while i < n:
        c = s[i]
        if c in ' \t\r\n':
            i += 1
            continue
        if c == '/' and i + 1 < n and s[i+1] == '/':
            while i < n and s[i] != '\n':
                i += 1
            continue
        if c == '/' and i + 1 < n and s[i+1] == '*':
            i += 2
            depth = 1
            while i < n and depth:
                if s[i] == '/' and i + 1 < n and s[i+1] == '*':
                    depth += 1; i += 2
                elif s[i] == '*' and i + 1 < n and s[i+1] == '/':
                    depth -= 1; i += 2
                else:
                    i += 1
            continue
        if c == 'r' and (i + 1 < n and (s[i+1] == '"' or s[i+1] == '#')) and not (out and (out[-1].isalnum() or out[-1] == '_')):
            # raw string r"..." or r#"..."#
            j = i + 1
            hashes = 0
            while j < n and s[j] == '#':
                hashes += 1; j += 1
            if j < n and s[j] == '"':
                j += 1
                term = '"' + '#' * hashes
                k = s.find(term, j)
                if k == -1:
                    out.append(s[i:]); break
                out.append(s[i:k+len(term)]); i = k + len(term); continue
        if c == 'b' and i + 1 < n and (s[i+1] == '"' or (s[i+1] == 'r' and i + 2 < n and s[i+2] in '"#')):
            out.append('b'); i += 1; continue
        if c == '"':
            j = i + 1
            while j < n:
                if s[j] == '\\':
                    j += 2
                elif s[j] == '"':
                    j += 1; break
                else:
                    j += 1
            out.append(s[i:j]); i = j; continue
        out.append(c)
        i += 1
    return ''.join(out)

def main():
    base = sys.argv[1]
    files = sys.argv[2:]
    roots = [d for d in glob.glob('/home/wow/orca/workspaces/occluview-public/*') if os.path.isdir(d)]
    ok = True
    for f in files:
        rel = os.path.relpath(f, base)
        cur = code_tokens(open(f).read())
        candidates = []
        for r in roots:
            p = os.path.join(r, rel)
            if os.path.exists(p) and p != f:
                candidates.append(p)
        match = None
        for p in candidates:
            if code_tokens(open(p).read()) == cur:
                match = p; break
        if match:
            print(f"OK   {rel}  (vs {os.path.relpath(match, '/home/wow/orca/workspaces/occluview-public')})")
        else:
            ok = False
            # find closest by length
            best = None
            for p in candidates:
                t = code_tokens(open(p).read())
                d = abs(len(t) - len(cur))
                if best is None or d < best[0]:
                    best = (d, p, t)
            print(f"FAIL {rel}  closest={best[1] if best else None} len_cur={len(cur)} len_base={len(best[2]) if best else None}")
    sys.exit(0 if ok else 1)

main()
