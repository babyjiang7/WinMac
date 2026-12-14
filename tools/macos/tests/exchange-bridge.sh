#!/bin/bash
set -euo pipefail
root=$(cd "$(dirname "$0")/../../.." && pwd)
cache=${1:?Expected the verified HairOnly VSH2}
optimized=${2:?Expected the deployed optimized DXIL}
work=$(mktemp -d "${TMPDIR:-/tmp}/exchange-test.XXXXXX")
trap 'rm -f "$work"/{check,original,output,uniform}; rmdir "$work"' EXIT
export WINMAC_MSC_LIB="${WINMAC_MSC_LIB:-$root/target/wine-cx/lib/external/D3DMetal.framework/Versions/A/Resources/libmetalirconverter.dylib}"
export WINMAC_EXCHANGE_28=1 WINMAC_METAL_NO_CACHE=1
bridge="$root/target/exchange/x86_64-unix/winmac_metal.so"
test "$(shasum -a 256 < "$cache" | cut -d' ' -f1)" = e073d4e55f0ea3d7a8878c3fabcad3ca1f5f5a3ab4b5b92d38c2a242213100ce
(cd "$root" && cargo run --quiet --locked --offline -p winmac-shader --example hair_exchange -- original) < "$cache" > "$work/original"
(cd "$root" && cargo run --quiet --locked --offline -p winmac-shader --example hair_exchange -- uniform) < "$cache" > "$work/uniform"
cmp "$work/uniform" "$optimized"
{
    printf '%s\n' '#import <Foundation/Foundation.h>' '#include <dlfcn.h>' 'typedef uint64_t u64;'
    sed -n '/^#define ABI /p; /^struct init_args /p; /^struct pipeline_args /p; /^struct release_args /p' "$root/tools/macos/metal-bridge.sh"
    cat <<'OBJC'
int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc!=3) return 1;
        void *library=dlopen(argv[1],RTLD_NOW|RTLD_LOCAL);
        if (!library) { fprintf(stderr,"%s\n",dlerror()); return 1; }
        uint32_t (**calls)(void *)=dlsym(library,"__wine_unix_call_funcs");
        struct init_args init={.abi=ABI};
        if (!calls || calls[0](&init) || !init.ok) return 1;
        NSData *program=[NSData dataWithContentsOfFile:@(argv[2])];
        struct pipeline_args pipeline={.dxil=(uintptr_t)program.bytes,.len=program.length};
        if (calls[6](&pipeline) || !pipeline.ok || !pipeline.handle) {
            fprintf(stderr,"%s\n",pipeline.err);
            return 1;
        }
        struct release_args release={.handle=pipeline.handle};
        calls[5](&release);
        return pipeline.threads_x!=8 || pipeline.threads_y!=8 || pipeline.threads_z!=1;
    }
}
OBJC
} | /usr/bin/clang -arch x86_64 -O2 -fobjc-arc -framework Foundation -x objective-c - -o "$work/check"
WINMAC_EXCHANGE_28=0 WINMAC_EXCHANGE_DXIL="$optimized" "$work/check" "$bridge" "$work/original" > "$work/output" 2>&1 || { cat "$work/output"; exit 1; }
if grep -q 'exchange28:' "$work/output"; then exit 1; fi
for candidate in "$optimized" "$work/original" "$work/absent"; do
    WINMAC_EXCHANGE_DXIL="$candidate" "$work/check" "$bridge" "$work/original" > "$work/output" 2>&1 || { cat "$work/output"; exit 1; }
    if [[ "$candidate" == "$optimized" ]]; then
        grep 'exchange28: uniform HairOnly active=1' "$work/output"
    else
        grep 'exchange28: original pipeline' "$work/output"
    fi
done
echo 'Exchange bridge checks passed'
