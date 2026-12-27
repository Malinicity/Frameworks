//! The system packages. The installer never asks for administrator rights: it
//! names them, with the command of this distribution, for the user to run. The
//! compiler and the C library are told by the builder's own check; here are
//! only the programs the installer and the editor run and the graphics driver.

use super::places::Places;
use std::fs;
use std::path::Path;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Need {
    Compiler,
    Curl,
    Unzip,
    Xdg,
    Graphics,
}

impl Need {
    pub(super) const fn told(self) -> &'static str {
        match self {
            Self::Compiler => "a C compiler and the C library development files",
            Self::Curl => "curl, which downloads what is missing",
            Self::Unzip => "unzip, which opens the Godot download",
            Self::Xdg => "xdg-utils, which opens pages and the manual",
            Self::Graphics => "a Vulkan or OpenGL driver",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Family {
    Pacman,
    Apt,
    Dnf,
    Zypper,
    Unknown,
}

impl Family {
    /// The family of an `os-release` file, by its `ID` and then `ID_LIKE`.
    pub(super) fn of(os_release: &str) -> Self {
        let value = |name: &str| {
            os_release.lines().find_map(|line| {
                let held = line.strip_prefix(name)?.strip_prefix('=')?;
                Some(held.trim().trim_matches(['"', '\'']))
            })
        };
        let named = [value("ID"), value("ID_LIKE")];
        let words = named.into_iter().flatten().flat_map(str::split_whitespace);
        for word in words {
            match word {
                "arch" | "archlinux" | "manjaro" => return Self::Pacman,
                "debian" | "ubuntu" => return Self::Apt,
                "fedora" | "rhel" | "centos" => return Self::Dnf,
                "suse" | "opensuse" | "opensuse-tumbleweed" | "opensuse-leap" => {
                    return Self::Zypper;
                }
                _ => {}
            }
        }
        Self::Unknown
    }

    const fn install(self) -> Option<&'static str> {
        match self {
            Self::Pacman => Some("sudo pacman -S --needed"),
            Self::Apt => Some("sudo apt install"),
            Self::Dnf => Some("sudo dnf install"),
            Self::Zypper => Some("sudo zypper install"),
            Self::Unknown => None,
        }
    }

    const fn packages(self, need: Need) -> &'static str {
        match (need, self) {
            (Need::Compiler, Self::Pacman) => "gcc glibc",
            (Need::Compiler, Self::Apt) => "gcc libc6-dev",
            (Need::Compiler, _) => "gcc glibc-devel",
            (Need::Curl, _) => "curl",
            (Need::Unzip, _) => "unzip",
            (Need::Xdg, _) => "xdg-utils",
            (Need::Graphics, Self::Pacman) => "mesa vulkan-icd-loader",
            (Need::Graphics, Self::Apt) => "libgl1 libvulkan1 mesa-vulkan-drivers",
            (Need::Graphics, Self::Zypper) => "Mesa-libGL1 libvulkan1",
            (Need::Graphics, _) => "mesa-libGL vulkan-loader mesa-vulkan-drivers",
        }
    }

    /// The one command that installs everything `needed`.
    pub(super) fn command(self, needed: &[Need]) -> Option<String> {
        if needed.is_empty() {
            return None;
        }
        let mut command = String::from(self.install()?);
        for need in needed {
            command.extend([" ", self.packages(*need)]);
        }
        Some(command)
    }
}

/// The family of the system under `root`.
pub(super) fn family(root: &Path) -> Family {
    let held = ["etc/os-release", "usr/lib/os-release"]
        .iter()
        .find_map(|file| fs::read_to_string(root.join(file)).ok());
    held.map_or(Family::Unknown, |held| Family::of(&held))
}

const LIBRARIES: [&str; 3] = ["usr/lib", "usr/lib64", "usr/lib/x86_64-linux-gnu"];
const DRIVERS: [&str; 2] = ["usr/share/vulkan/icd.d", "etc/vulkan/icd.d"];

/// Whether the system under `root` has something that draws: OpenGL, or the
/// Vulkan loader with a driver.
fn graphics(root: &Path) -> bool {
    let library = |name: &str| {
        LIBRARIES
            .iter()
            .any(|folder| root.join(folder).join(name).exists())
    };
    let driver = DRIVERS
        .iter()
        .any(|folder| fs::read_dir(root.join(folder)).is_ok_and(|mut held| held.next().is_some()));
    library("libGL.so.1") || library("libEGL.so.1") || (library("libvulkan.so.1") && driver)
}

/// What the system under `root` lacks. `compiler` is what the builder's check
/// said; the download programs matter only when there is a `download`.
pub(super) fn lacking(
    places: &Places,
    root: &Path,
    compiler: bool,
    download: bool,
    archive: bool,
) -> Vec<Need> {
    let absent = |program: &str| places.found(program).is_none();
    [
        (Need::Compiler, compiler),
        (Need::Curl, download && absent("curl")),
        (Need::Unzip, archive && absent("unzip")),
        (Need::Xdg, absent("xdg-open")),
        (Need::Graphics, !graphics(root)),
    ]
    .into_iter()
    .filter_map(|(need, lacks)| lacks.then_some(need))
    .collect()
}
