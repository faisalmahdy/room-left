#!/bin/sh
# Runs Room Left on an iPhone and an iPad simulator and keeps a picture of
# every screen. Needs Xcode with a simulator, Rust with the simulator target
# and XcodeGen. It adds one made-up name to /etc/hosts, which asks for sudo.
#
#   Walk/run.sh <work folder>
#
# Pictures, a recording and the logs end up in <work folder>/out.
set -eu

work="${1:?usage: run.sh <work folder>}"
here="$(cd "$(dirname "$0")" && pwd)"
ios="$(dirname "$here")"
out="$work/out"
id=org.example.RoomLeftCapacity
host=box.tail1234.ts.net
arch="$(uname -m)"
failed=0

rm -rf "$work"
mkdir -p "$out" "$work/tls"

echo "== Build the app for the simulator"
xcodebuild -project "$ios/RoomLeft.xcodeproj" -target RoomLeft -configuration Release -sdk iphonesimulator \
  ARCHS="$arch" ONLY_ACTIVE_ARCH=NO SYMROOT="$work/products" OBJROOT="$work/objects" build > "$out/build-app.log" 2>&1 ||
  { tail -60 "$out/build-app.log"; exit 1; }
app="$work/products/Release-iphonesimulator/RoomLeft.app"
test -s "$app/RoomLeft"

echo "== Build the test that walks through it"
command -v xcodegen > /dev/null || brew install xcodegen
(cd "$here" && xcodegen generate --quiet)
xcodebuild build-for-testing -project "$here/Walk.xcodeproj" -scheme Walk -sdk iphonesimulator \
  -destination "generic/platform=iOS Simulator" -derivedDataPath "$work/derived" \
  ARCHS="$arch" ONLY_ACTIVE_ARCH=NO > "$out/build-walk.log" 2>&1 ||
  { grep -E "error|warning: unre" "$out/build-walk.log" | head -40; tail -30 "$out/build-walk.log"; exit 1; }

echo "== Start a stand-in server at https://$host:8443"
cat > "$work/tls/ca.cnf" <<'EOF'
[req]
distinguished_name = dn
x509_extensions = ca
prompt = no
[dn]
CN = Room Left simulator run
[ca]
basicConstraints = critical,CA:TRUE
keyUsage = critical,keyCertSign,cRLSign
subjectKeyIdentifier = hash
EOF
cat > "$work/tls/leaf.cnf" <<EOF
[req]
distinguished_name = dn
prompt = no
[dn]
CN = $host
[leaf]
basicConstraints = CA:FALSE
keyUsage = critical,digitalSignature,keyEncipherment
extendedKeyUsage = serverAuth
subjectAltName = DNS:$host
EOF
(
  cd "$work/tls"
  openssl req -x509 -newkey rsa:2048 -nodes -sha256 -days 30 -config ca.cnf -keyout ca.key -out ca.pem 2> /dev/null
  openssl req -new -newkey rsa:2048 -nodes -config leaf.cnf -keyout leaf.key -out leaf.csr 2> /dev/null
  openssl x509 -req -in leaf.csr -CA ca.pem -CAkey ca.key -CAcreateserial -sha256 -days 30 \
    -extfile leaf.cnf -extensions leaf -out leaf.pem 2> /dev/null
)
grep -q " $host\$" /etc/hosts || echo "127.0.0.1 $host" | sudo tee -a /etc/hosts > /dev/null
python3 "$here/server.py" "$work/tls/leaf.pem" "$work/tls/leaf.key" 8443 "$work/offline" > "$out/server.log" 2>&1 &
server=$!
trap 'kill $server 2> /dev/null || true' EXIT
tries=0
until curl -fsS --cacert "$work/tls/ca.pem" "https://$host:8443/v1/capacity" > /dev/null 2>&1; do
  tries=$((tries + 1))
  [ "$tries" -lt 40 ] || { echo "error: the stand-in server did not start"; cat "$out/server.log"; exit 1; }
  sleep 0.5
done

# The newest iPhone or iPad the installed simulators have.
pick() {
  xcrun simctl list devices available -j | python3 -c '
import json, re, sys
kind, wanted = sys.argv[1], sys.argv[2].split("|")
runtimes = json.load(sys.stdin)["devices"]
def version(key):
    found = re.search(r"iOS-(\d+)-(\d+)", key)
    return (int(found.group(1)), int(found.group(2))) if found else None
for key in sorted((k for k in runtimes if version(k)), key=version, reverse=True):
    devices = [d for d in runtimes[key] if d["name"].startswith(kind)]
    for name in wanted:
        for device in devices:
            if device["name"] == name:
                print(device["udid"]); sys.exit()
    if devices:
        print(devices[0]["udid"]); sys.exit()
sys.exit("error: no " + kind + " simulator is installed")
' "$1" "$2"
}

# One walk: <device id> <folder> <test> [recording]
walk() {
  mkdir -p "$3"
  xcrun simctl uninstall "$1" "$id" > /dev/null 2>&1 || true
  xcrun simctl install "$1" "$app"
  recorder=""
  if [ -n "${5:-}" ]; then
    xcrun simctl io "$1" recordVideo --codec h264 --force "$5" > /dev/null 2>&1 &
    recorder=$!
    sleep 2
  fi
  TEST_RUNNER_SHOTS="$3" TEST_RUNNER_HOST="$host" TEST_RUNNER_OFFLINE="$work/offline" TEST_RUNNER_TEXT="${text:-}" \
    xcodebuild test-without-building -project "$here/Walk.xcodeproj" -scheme Walk \
    -destination "platform=iOS Simulator,id=$1" -derivedDataPath "$work/derived" \
    -resultBundlePath "$3/result.xcresult" "-only-testing:Walk/Walk/$4" > "$3/test.log" 2>&1 || {
      failed=1
      echo "-- $4 reported problems:"
      grep -E "error:|XCTAssert|failed|Could not" "$3/test.log" | head -40 || true
    }
  rm -f "$work/offline"
  if [ -n "$recorder" ]; then
    kill -INT "$recorder" 2> /dev/null || true
    wait "$recorder" 2> /dev/null || true
  fi
  # The test saves its pictures itself. If it could not, take them from its report.
  if ! ls "$3"/*.png > /dev/null 2>&1; then
    xcrun xcresulttool export attachments --path "$3/result.xcresult" --output-path "$3" > /dev/null 2>&1 || true
  fi
  echo "-- $4: $(find "$3" -name '*.png' | wc -l | tr -d ' ') pictures"
}

device() {
  kind="$1"
  udid="$(pick "$1" "$2")"
  folder="$out/$(echo "$kind" | tr '[:upper:]' '[:lower:]')"
  mkdir -p "$folder"
  echo "== $kind: $(xcrun simctl list devices | grep "$udid" | sed 's/^ *//')"
  xcrun simctl boot "$udid" 2> /dev/null || true
  xcrun simctl bootstatus "$udid" -b > /dev/null
  xcrun simctl keychain "$udid" add-root-cert "$work/tls/ca.pem"

  # First of all: does it start and stay running, with nothing driving it?
  xcrun simctl install "$udid" "$app"
  started="$(xcrun simctl launch "$udid" "$id" 2>&1)" || true
  sleep 8
  xcrun simctl io "$udid" screenshot "$folder/first-launch.png" > /dev/null 2>&1 || true
  if kill -0 "${started##*: }" 2> /dev/null; then
    echo "-- launched and still running after 8 seconds ($started)"
  else
    echo "error: Room Left did not stay running after launch ($started)"
    failed=1
  fi
  xcrun simctl terminate "$udid" "$id" || true

  walk "$udid" "$folder/sample" testSample "${3:+$folder/sample.mov}"
  walk "$udid" "$folder/live" testLive "${3:+$folder/live.mov}"
  for text in extra-extra-extra-large accessibility-extra-large; do
    xcrun simctl ui "$udid" content_size "$text" || echo "warning: could not set the text size to $text"
    walk "$udid" "$folder/text-$text" testLargeText
  done
  text=""
  xcrun simctl ui "$udid" content_size large || true
  xcrun simctl shutdown "$udid" || true
}

xcrun simctl list devices available
device iPhone "iPhone 17 Pro|iPhone 17|iPhone 16 Pro|iPhone 16|iPhone 15" record
device iPad "iPad Air 11-inch (M3)|iPad (A16)|iPad Air 11-inch (M2)|iPad Pro 11-inch (M5)|iPad Pro 11-inch (M4)"

# A crash leaves a report behind even when a later step went well.
mkdir -p "$out/crashes"
find "$HOME/Library/Logs/DiagnosticReports" -name 'RoomLeft*' -newer "$out/build-app.log" -exec cp {} "$out/crashes/" \; 2> /dev/null || true
if [ -n "$(ls "$out/crashes")" ]; then
  echo "error: Room Left crashed: $(ls "$out/crashes")"
  failed=1
fi
# The reports hold every picture a second time.
find "$out" -name '*.xcresult' -prune -exec rm -rf {} +
echo "== $(find "$out" -name '*.png' | wc -l | tr -d ' ') pictures in $out"
exit "$failed"
