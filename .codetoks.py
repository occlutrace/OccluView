import sys, re
def code_lines(path):
    out=[]
    inblock=False
    for line in open(path, encoding='utf-8'):
        s=line.rstrip('\n')
        if inblock:
            if '*/' in s:
                s=s.split('*/',1)[1]
                inblock=False
                if s.strip()=='' : continue
                out.append(s.rstrip())
            continue
        st=s.lstrip()
        if st.startswith('//'):
            continue
        if st.startswith('/*'):
            rest=st[2:]
            if '*/' in rest:
                rest=rest.split('*/',1)[1]
                if rest.strip()=='' : continue
                out.append(rest.rstrip())
            else:
                inblock=True
            continue
        if st=='':
            continue
        out.append(s.rstrip())
    return out
a=code_lines(sys.argv[1]); b=code_lines(sys.argv[2])
if a==b:
    print("CODE-IDENTICAL", len(a), sys.argv[1])
else:
    print("DIFF", len(a), len(b))
    import difflib
    for l in list(difflib.unified_diff(a,b,'pristine','current',lineterm=''))[:60]:
        print(l)
