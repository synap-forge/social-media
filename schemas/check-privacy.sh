#!/usr/bin/env bash
# Fails if a table definition has a column that could hold raw text, a handle, a DID, an IP address or a post id.
# Rules: docs/privacy.md. A column name is checked word by word (split at underscores), so 'precipitation_mm' is fine
# and 'client_ip' or 'post_text' is not.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
forbidden='text|handle|did|ip|content|body|author|username|user|email|comment|message|uri|url|rkey|cid|post_id|link|ip_address'
bad=0
while IFS= read -r file; do
  # column lines: two spaces, a lower-case name, then a type; skip comments, PRIMARY KEY and WITH lines
  while IFS= read -r name; do
    for word in ${name//_/ }; do
      if [[ "${word}" =~ ^(${forbidden})$ ]]; then
        echo "FORBIDDEN column '${name}' in ${file#"${here}"/}" >&2
        bad=1
      fi
    done
  done < <(sed -n -E 's/^  ([a-z][a-z0-9_]*)[[:space:]]+(STRING|INT|BIGINT|DOUBLE|BOOLEAN|TIMESTAMP_LTZ).*/\1/p' "${file}")
done < <(find "${here}/fluss" -name '*.sql' | sort)
if [[ "${bad}" -ne 0 ]]; then
  exit 1
fi
echo "OK: no column in schemas/fluss can hold text, handles, DIDs, IPs or post ids"
