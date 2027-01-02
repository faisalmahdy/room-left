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
# Only the last line of this script may report success.
finished=0
trap 'kill $server 2> /dev/null || true; [ "$finished" = 1 ] || exit 1' EXIT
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

# Notes how busy the app is every few seconds. When it is very busy, also
# notes what it is doing, a few times at most.
observe() {
  while :; do
    pid="$(pgrep -x RoomLeft | head -1 || true)"
    if [ -n "$pid" ]; then
      cpu="$(ps -o %cpu= -p "$pid" 2> /dev/null | tr -d ' ' || true)"
      echo "$(date +%H:%M:%S) $cpu" >> "$1/cpu.log"
      case "${cpu%%.*}" in
        '' | [0-9] | [1-3][0-9]) ;;
        *)
          taken="$(find "$1" -name 'busy-*.txt' | wc -l | tr -d ' ')"
          if [ "$taken" -lt 3 ]; then
            sample "$pid" 3 -file "$1/busy-$((taken + 1)).txt" > /dev/null 2>&1 ||
              sudo sample "$pid" 3 -file "$1/busy-$((taken + 1)).txt" > /dev/null 2>&1 || true
          fi ;;
      esac
    fi
    sleep 4
  done
}

# One walk: <device id> <folder> <test> [recording]
walk() {
  phone="$1"
  shots="$2"
  name="$3"
  film="${4:-}"
  mkdir -p "$shots"
  xcrun simctl uninstall "$phone" "$id" > /dev/null 2>&1 || true
  xcrun simctl install "$phone" "$app"
  recorder=""
  if [ -n "$film" ]; then
    xcrun simctl io "$phone" recordVideo --codec h264 --force "$film" > /dev/null 2>&1 &
    recorder=$!
    sleep 2
  fi
  observe "$shots" &
  observer=$!
  TEST_RUNNER_SHOTS="$shots" TEST_RUNNER_HOST="$host" TEST_RUNNER_OFFLINE="$work/offline" \
    TEST_RUNNER_TEXT="${text:-}" TEST_RUNNER_LOOK="${look:-light}" \
    xcodebuild test-without-building -project "$here/Walk.xcodeproj" -scheme Walk \
    -destination "platform=iOS Simulator,id=$phone" -derivedDataPath "$work/derived" \
    -resultBundlePath "$shots/result.xcresult" "-only-testing:Walk/Walk/$name" > "$shots/test.log" 2>&1 || {
      failed=1
      echo "-- $name reported problems:"
      grep -E "error:|XCTAssert|failed|Could not" "$shots/test.log" | head -40 || true
    }
  kill "$observer" 2> /dev/null || true
  wait "$observer" 2> /dev/null || true
  rm -f "$work/offline"
  if [ -n "$recorder" ]; then
    kill -INT "$recorder" 2> /dev/null || true
    wait "$recorder" 2> /dev/null || true
  fi
  # The test saves its pictures itself. If it could not, take them from its report.
  if ! ls "$shots"/*.png > /dev/null 2>&1; then
    xcrun xcresulttool export attachments --path "$shots/result.xcresult" --output-path "$shots" > /dev/null 2>&1 || true
  fi
  pictures="$(find "$shots" -name '*.png' | wc -l | tr -d ' ')"
  busiest="$(sort -k2 -n -r "$shots/cpu.log" 2> /dev/null | head -1 | cut -d' ' -f2)"
  echo "-- $name: $pictures pictures, busiest moment ${busiest:-?}% of one processor"
  # A walk that ran nothing must not pass for one that went well.
  if ! grep -q "Test Case .*$name.* passed" "$shots/test.log" || [ "$pictures" -eq 0 ]; then
    grep -q "Test Case .*$name" "$shots/test.log" || { echo "error: $name did not run"; tail -20 "$shots/test.log"; }
    failed=1
  fi
}

# Processor seconds the app has used so far.
spent() {
  ps -o time= -p "$1" 2> /dev/null | awk -F: '{ s = 0; for (i = 1; i <= NF; i++) s = s * 60 + $i; print s }'
}

# Waits for the test to say where it is, then measures the app there: <folder> <mark> <seconds>
gauge() {
  until [ -e "$1/$2" ] || [ -e "$1/over" ]; do sleep 0.5; done
  [ -e "$1/$2" ] || return 0
  pid="$(pgrep -x RoomLeft | head -1 || true)"
  [ -n "$pid" ] || return 0
  before="$(spent "$pid")"
  sleep "$3"
  after="$(spent "$pid")"
  echo "${before:-0} ${after:-0} $3" | awk '{ printf "%.0f\n", ($2 - $1) / $3 * 100 }' > "$1/$2.percent"
}

# The same still minute on the Devices tab in several trial builds of the app,
# to see which part of that screen keeps the app busy: <device id> <folder>
compare() {
  if [ -n "$(git -C "$ios" status --porcelain -- RoomLeft)" ]; then
    echo "error: the comparison rewrites ios/RoomLeft, which has changes that are not committed"
    failed=1
    return 0
  fi
  made="$app"
  mkdir -p "$work/trial/kept"
  cp -R "$made" "$work/trial/kept/RoomLeft.app"
  for variant in ${VARIANTS:-$(python3 "$here/variants.py" --list)}; do
    python3 "$here/variants.py" "$variant" "$ios"
    built=0
    xcodebuild -project "$ios/RoomLeft.xcodeproj" -target RoomLeft -configuration Release -sdk iphonesimulator \
      ARCHS="$arch" ONLY_ACTIVE_ARCH=NO SYMROOT="$work/products" OBJROOT="$work/objects" build \
      > "$out/build-$variant.log" 2>&1 && built=1
    git -C "$ios" checkout -q -- RoomLeft
    if [ "$built" = 0 ]; then
      echo "-- $variant did not build"; grep -E "error" "$out/build-$variant.log" | head -10; failed=1
      continue
    fi
    rm -rf "$work/trial/$variant"
    mkdir -p "$work/trial/$variant" "$2/$variant"
    cp -R "$made" "$work/trial/$variant/RoomLeft.app"
    app="$work/trial/$variant/RoomLeft.app"
    (gauge "$2/$variant" at-glance 10; gauge "$2/$variant" at-devices 24) &
    gauging=$!
    walk "$1" "$2/$variant" testStill
    touch "$2/$variant/over"
    wait "$gauging" 2> /dev/null || true
    echo "-- $variant: home screen $(cat "$2/$variant/at-glance.percent" 2> /dev/null || echo "?")%," \
      "Devices $(cat "$2/$variant/at-devices.percent" 2> /dev/null || echo "?")% of one processor"
  done
  app="$work/trial/kept/RoomLeft.app"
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

  for look in $looks; do
    xcrun simctl ui "$udid" appearance "$look" || echo "warning: could not turn the simulator $look"
    in="$folder"
    [ "$look" = light ] || in="$folder/$look"
    case " $walks " in *" sample "*) walk "$udid" "$in/sample" testSample "${3:+$in/sample.mov}" ;; esac
    case " $walks " in *" live "*) walk "$udid" "$in/live" testLive ;; esac
    case " $walks " in *" devices "*) walk "$udid" "$in/devices" testLiveDevices ;; esac
  done
  look=light
  xcrun simctl ui "$udid" appearance light || true
  case " $walks " in *" still "*) compare "$udid" "$folder/still" ;; esac
  case " $walks " in *" text "*)
    for text in extra-extra-extra-large accessibility-extra-large; do
      xcrun simctl ui "$udid" content_size "$text" || echo "warning: could not set the text size to $text"
      walk "$udid" "$folder/text-$text" testLargeText
    done
    text=""
    xcrun simctl ui "$udid" content_size large || true ;;
  esac
  xcrun simctl shutdown "$udid" || true
}

# WALKS, KINDS and LOOKS narrow a run, and FILM=1 keeps recordings of the sample walk.
# The walk named "still" is only run when asked for: it compares trial builds.
walks="${WALKS:-sample live devices text}"
kinds="${KINDS:-iPhone iPad}"
looks="${LOOKS:-light dark}"
case " $kinds " in *" iPhone "*)
  device iPhone "iPhone 17 Pro|iPhone 17|iPhone 16 Pro|iPhone 16|iPhone 15" ${FILM:+record} ;;
esac
case " $kinds " in *" iPad "*)
  device iPad "iPad Air 11-inch (M3)|iPad (A16)|iPad Air 11-inch (M2)|iPad Pro 11-inch (M5)|iPad Pro 11-inch (M4)" ;;
esac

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
finished=1
exit "$failed"
