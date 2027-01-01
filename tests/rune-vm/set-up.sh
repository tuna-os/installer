#!/bin/bash
# Runs in the build of the image: what a person needs to try the installer, an
# account that is logged in at boot, and no first-boot assistant in the way.
set -euxo pipefail
desktop=$1 commit=$2
user=tester home=/var/home/tester

# A Japanese input method, its fonts, Orca and a voice for it. GNOME and
# Pantheon bring IBus; the other four get Fcitx 5.
case $desktop in gnome | pantheon) ime=ibus ;; *) ime=fcitx5 ;; esac
if command -v dnf >/dev/null; then
    packages=(orca speech-dispatcher-espeak-ng espeak-ng google-noto-sans-cjk-fonts mesa-vulkan-drivers)
    if [ $ime = ibus ]; then packages+=(ibus ibus-anthy); else
        packages+=(fcitx5 fcitx5-anthy fcitx5-gtk fcitx5-qt fcitx5-configtool)
    fi
    # The self-check found no terminal on bonito:niri.
    [ $desktop != niri ] || packages+=(foot)
    dnf -y install "${packages[@]}"
elif command -v pacman >/dev/null; then
    packages=(orca speech-dispatcher espeak-ng noto-fonts-cjk vulkan-swrast vulkan-virtio)
    if [ $ime = ibus ]; then packages+=(ibus ibus-anthy); else
        packages+=(fcitx5 fcitx5-anthy fcitx5-gtk fcitx5-qt fcitx5-configtool)
    fi
    # Not -u: that would try the newest desktop of Arch, not the one of the image.
    pacman -Sy --noconfirm --needed "${packages[@]}"
else
    echo "no known package manager in this image" >&2
    exit 1
fi

printf 'desktop: %s\ninstaller commit: %s\n' "$desktop" "$commit" >/usr/share/rune-vm
mkdir -p /var/home
useradd --create-home --home-dir "$home" --groups wheel --comment "Tester" $user
echo "$user:$user" | chpasswd

# Logged in at boot, by the display manager that the image starts.
link=/etc/systemd/system/display-manager.service
unit=$(basename "$(readlink -f $link)")
greetd() {
    local config
    config=$(sed -nE 's/^ExecStart=.*(--config|-c)[= ]+([^ ]+).*/\2/p' "$(readlink -f $link)")
    printf '\n[initial_session]\nuser = "%s"\ncommand = "%s"\n' $user "$1" >>"${config:-/etc/greetd/config.toml}"
}
case $unit in
gdm.service)
    printf '[daemon]\nAutomaticLoginEnable=True\nAutomaticLogin=%s\nInitialSetupEnable=False\n' $user >/etc/gdm/custom.conf ;;
sddm.service | plasmalogin.service)
    mkdir -p "/etc/${unit%.service}.conf.d"
    printf '[Autologin]\nUser=%s\nSession=plasma\n' $user >"/etc/${unit%.service}.conf.d/rune-vm.conf" ;;
lightdm.service)
    session=$(find /usr/share/xsessions /usr/share/wayland-sessions -name 'xfce*.desktop' -o -name 'pantheon*.desktop' 2>/dev/null | head -1) || true
    mkdir -p /etc/lightdm/lightdm.conf.d
    printf '[Seat:*]\nautologin-user=%s\nautologin-session=%s\n' $user "$(basename "$session" .desktop)" >/etc/lightdm/lightdm.conf.d/90-rune-vm.conf
    groupadd -f autologin
    usermod -aG autologin $user ;;
greetd.service | cosmic-greeter.service)
    case $desktop in cosmic) greetd cosmic-session ;; niri) greetd niri-session ;; *) exit 1 ;; esac ;;
*)
    echo "no automatic login for $unit" >&2
    exit 1 ;;
esac

# The assistants of a first start.
mkdir -p $home/.config/autostart
echo yes >$home/.config/gnome-initial-setup-done
touch $home/.config/cosmic-initial-setup-done /etc/plasma-setup-done
printf '[General]\nLastSeenVersion=99.0.0\nShouldShow=false\n' >$home/.config/plasma-welcomerc
printf '[Desktop Entry]\nType=Application\nName=Onboarding\nHidden=true\n' >$home/.config/autostart/io.elementary.onboarding.desktop
for folder in DankMaterialShell dms; do
    mkdir -p "$home/.config/$folder"
    touch "$home/.config/$folder/.firstlaunch"
done

# Nothing is downloaded or updated, and the screen doesn't lock while someone listens.
for unit in flatpak-preinstall.service uupd.timer bootc-fetch-apply-updates.timer rpm-ostreed-automatic.timer; do
    ln -sf /dev/null "/etc/systemd/system/$unit"
done
mkdir -p /etc/dconf/db/local.d /etc/dconf/profile /etc/xdg
[ -f /etc/dconf/profile/user ] || printf 'user-db:user\nsystem-db:local\n' >/etc/dconf/profile/user
cat >/etc/dconf/db/local.d/90-rune-vm <<EOF
[org/gnome/desktop/session]
idle-delay=uint32 0
[org/gnome/shell]
welcome-dialog-last-shown-version='4294967295'
[org/gnome/desktop/input-sources]
sources=[('xkb', 'us'), ('ibus', 'anthy')]
EOF
dconf update
printf '[Daemon]\nAutolock=false\nTimeout=0\n' >/etc/xdg/kscreenlockerrc

# The input method.
if [ $ime = fcitx5 ]; then
    mkdir -p $home/.config/fcitx5
    cat >$home/.config/fcitx5/profile <<EOF
[Groups/0]
Name=Default
Default Layout=us
DefaultIM=anthy

[Groups/0/Items/0]
Name=keyboard-us

[Groups/0/Items/1]
Name=anthy

[GroupOrder]
0=Default
EOF
    printf '[Wayland]\nInputMethod=/usr/share/applications/org.fcitx.Fcitx5.desktop\n' >>$home/.config/kwinrc
    # Plasma starts it through KWin.
    [ $desktop = kde ] || cp /usr/share/applications/org.fcitx.Fcitx5.desktop $home/.config/autostart/
    echo 'XMODIFIERS=@im=fcitx' >>/etc/environment
elif [ $desktop = pantheon ]; then
    printf '[Desktop Entry]\nType=Application\nName=IBus\nExec=ibus-daemon --daemonize --replace --xim\n' >$home/.config/autostart/ibus.desktop
fi

# The recipe of the image leaves out the account and other pages, and the phone with them.
python3 - /etc/bootc-installer/recipe.json <<'EOF'
import json, os, sys
path = sys.argv[1]
recipe = json.load(open(path)) if os.path.exists(path) else {}
pages = ["welcome", "language", "keyboard", "timezone", "disk", "encryption", "user"]
recipe["steps"] = {page: {"template": page} for page in pages + ["qr_companion"]}
recipe["images"] = [{"needs_user_creation": True}]
os.makedirs(os.path.dirname(path), exist_ok=True)
json.dump(recipe, open(path, "w"), indent=2)
EOF

# The phone form.
if command -v firewall-offline-cmd >/dev/null; then firewall-offline-cmd --add-port=8443/tcp; fi

# The runs, in the menu of the desktop.
entry() {
    printf '[Desktop Entry]\nType=Application\nName=Try %s\nExec=try %s\nIcon=system-software-install\nCategories=System;\n' "$2" "$1" \
        >"/usr/share/applications/rune-vm-$1.desktop"
}
entry rehearsal "1 rehearsal"
entry pages "2 every page"
entry typing "3 typing and phone"
case $desktop in cosmic | xfce) entry access "4 accessibility button" ;; esac

# vm.sh --check boots with rune-vm.check; nothing else starts this.
cat >/etc/systemd/system/rune-vm-self-check.service <<EOF
[Unit]
ConditionKernelCommandLine=rune-vm.check
[Service]
Type=exec
ExecStart=/usr/libexec/rune-vm-self-check
StandardOutput=journal+console
StandardError=journal+console
EOF
mkdir -p /etc/systemd/system/graphical.target.wants
ln -s ../rune-vm-self-check.service /etc/systemd/system/graphical.target.wants/
chmod 0755 /usr/bin/try /usr/libexec/rune-vm-{self-check,drive}
ln -s ../libexec/rune-vm-drive /usr/bin/rune-vm-drive
chown -R $user: $home
