"""TEMPORARY: which network card does the machine hear with?"""
import re, subprocess, sys, time
from pathlib import Path
sys.dont_write_bytecode = True
import vm
folder = next(p.parent for p in Path.home().glob(".cache/**/disk.img")) if len(sys.argv) < 2 else Path(sys.argv[1])
print("folder", folder)
for name, device, user in [
    ("virtio", "virtio-net-pci", False), ("e1000e", "e1000e", False),
    ("virtio-slirp", "virtio-net-pci", True), ("virtio-plain", "virtio-net-pci,mrg_rxbuf=off,guest_tso4=off,guest_tso6=off,guest_uso4=off,guest_uso6=off,guest_csum=off", False),
    ("virtio-nomsi", "virtio-net-pci,vectors=0", False), ("virtio-norom", "virtio-net-pci,romfile=", False),
]:
    with vm.network() as wire:
        c = [str(x) for x in vm.machine(folder, wire, True, False)]
        c[c.index("virtio-net-pci,netdev=net")] = device + ",netdev=net"
        if user:
            c[next(i for i, x in enumerate(c) if x.startswith("stream,"))] = "user,id=net"
        log = Path(f"/tmp/net-{name}.log")
        c += ["-serial", f"file:{log}", "-object", f"filter-dump,id=d,netdev=net,file=/tmp/net-{name}.pcap"]
        q = subprocess.Popen(c)
        end = time.time() + 100
        while time.time() < end and "port: open" not in (log.read_text(errors="replace") if log.exists() else ""):
            time.sleep(1)
        said = vm.port_answers()
        q.terminate(); q.wait()
    print(f"RESULT {name} port={said}", flush=True)
    for line in log.read_text(errors="replace").splitlines():
        if re.search(r"DIAG .*(inet |virtio\d|enp|eth|e1000|Linux rune|RX|TX|^.*DIAG  *[0-9]+ +[0-9]+ )", line) and "firewalld" not in line:
            print("  ", line[:230])
    subprocess.run(["tcpdump", "-nr", f"/tmp/net-{name}.pcap", "-c", "25"], check=False)
