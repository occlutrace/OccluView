BEGIN{b=0;n=0}
{
  line=$0
  if (b) { n++; if (line ~ /\*\//) b=0; next }
  if (line ~ /^[ \t]*\/\//) { n++; next }
  if (line ~ /^[ \t]*\/\*/) { n++; if (line !~ /\*\//) b=1; next }
}
END{print n}
