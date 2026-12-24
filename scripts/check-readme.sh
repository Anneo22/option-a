#!/bin/sh
# Runs the built program on the README's examples. Usage: check-readme.sh <path to option-a>
app="$1"
failed=0
expect() {
  got="$("$app" --print "$1")"
  case "$got" in
    *"$2"*) echo "ok    $1" ;;
    *) echo "WRONG $1 gave $got, expected $2" >&2; failed=1 ;;
  esac
}
folder="$(mktemp -d)"
touch "$folder/My File.txt" "$folder/run.command"
expect "$folder/My\\ File.txt:42" 'File("'
expect "$folder/run.command" 'Edit("'
expect "example.com/page" 'Link("https://example.com/page")'
expect "someone@example.com" 'Link("mailto:someone@example.com")'
expect "12% of 340" 'value: "40.8"'
expect "(3 + 4) * 2" 'value: "14"'
expect "80 - 15%" 'value: "68"'
expect "35,000 ft" 'value: "10668"'
expect "5 km to mi" 'value: "3.107"'
expect "hello world" 'search?q=hello%20world'
exit "$failed"
