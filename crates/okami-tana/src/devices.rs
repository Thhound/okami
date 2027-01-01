use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::config::SshBookmark;

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct PartitionInfo {
    pub name: String,
    pub dev_path: String,
    pub parent_disk: String,
    pub disk_model: String,
    pub transport: String,
    pub label: String,
    pub partlabel: String,
    pub fstype: String,
    pub uuid: String,
    pub partuuid: String,
    pub mount_opts: String,
    pub size_bytes: u64,
    pub used_bytes: Option<u64>,
    pub avail_bytes: Option<u64>,
    pub mountpoint: Option<PathBuf>,
    pub removable: bool,
    pub read_only: bool,
    pub temp_c: Option<f32>,
}

impl PartitionInfo {
    pub fn display_name(&self) -> String {
        if !self.label.is_empty() {
            return self.label.clone();
        }
        if !self.partlabel.is_empty() && !self.partlabel.eq_ignore_ascii_case("basic data partition")
        {
            return self.partlabel.clone();
        }
        if self.mountpoint.as_deref() == Some(Path::new("/")) {
            return "Sistema".into();
        }
        if let Some(mp) = &self.mountpoint {
            if let Some(fname) = mp.file_name() {
                let s = fname.to_string_lossy();
                if !s.is_empty() {
                    return s.into_owned();
                }
            }
        }
        if !self.disk_model.is_empty() {
            return self.disk_model.clone();
        }
        self.name.clone()
    }

    pub fn bus_badge(&self) -> String {
        match self.transport.to_lowercase().as_str() {
            "nvme" => "NVMe".into(),
            "usb" => "USB".into(),
            "sata" => "SATA".into(),
            "mmc" => "SD/MMC".into(),
            "virtio" => "VirtIO".into(),
            "" => {
                if self.name.starts_with("nvme") {
                    "NVMe".into()
                } else if self.removable {
                    "USB".into()
                } else {
                    "Disco".into()
                }
            }
            other => other.to_uppercase(),
        }
    }

    pub fn icon(&self) -> &'static str {
        let t = self.transport.to_lowercase();
        if t == "usb" || self.removable {
            "󱊟"
        } else if t == "nvme" || self.name.starts_with("nvme") {
            "󰋊"
        } else if t == "mmc" {
            "󰑹"
        } else {
            "󰨣"
        }
    }

    pub fn usage_ratio(&self) -> Option<f32> {
        let used = self.used_bytes?;
        let total = match self.avail_bytes {
            Some(avail) if used + avail > 0 => used + avail,
            _ => self.size_bytes,
        };
        if total == 0 {
            return None;
        }
        Some((used as f32 / total as f32).clamp(0.0, 1.0))
    }

    pub fn is_system_boot(&self) -> bool {
        matches!(
            self.mountpoint.as_deref().and_then(|p| p.to_str()),
            Some("/boot") | Some("/boot/efi") | Some("/efi")
        )
    }

    pub fn can_unmount(&self) -> bool {
        let Some(mp) = &self.mountpoint else {
            return false;
        };
        mp != Path::new("/") && !self.is_system_boot()
    }
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct DiskHardware {
    pub name: String,
    pub dev_path: String,
    pub model: String,
    pub vendor: String,
    pub firmware: String,
    pub serial: String,
    pub transport: String,
    pub link_info: String,
    pub pttype: String,
    pub scheduler: String,
    pub rotational: bool,
    pub trim_supported: bool,
    pub log_sector: u32,
    pub phy_sector: u32,
    pub read_bytes_boot: u64,
    pub written_bytes_boot: u64,
    pub size_bytes: u64,
    pub removable: bool,
    pub temp_c: Option<f32>,
    pub partitions: Vec<PartitionInfo>,
}

impl DiskHardware {
    pub fn bus_badge(&self) -> String {
        match self.transport.to_lowercase().as_str() {
            "nvme" => "NVMe".into(),
            "usb" => "USB".into(),
            "sata" => "SATA".into(),
            "mmc" => "SD/MMC".into(),
            "" => {
                if self.name.starts_with("nvme") {
                    "NVMe".into()
                } else if self.removable {
                    "USB".into()
                } else {
                    "Disco".into()
                }
            }
            other => other.to_uppercase(),
        }
    }

    pub fn media_label(&self) -> &'static str {
        let t = self.transport.to_lowercase();
        if t == "usb" || self.removable {
            "Flash / Removível"
        } else if !self.rotational || t == "nvme" {
            "SSD (Estado Sólido)"
        } else {
            "HDD (Magnético)"
        }
    }

    pub fn icon(&self) -> &'static str {
        let t = self.transport.to_lowercase();
        if t == "usb" || self.removable {
            "󱊟"
        } else if t == "nvme" || self.name.starts_with("nvme") {
            "󰋊"
        } else if t == "mmc" {
            "󰑹"
        } else {
            "󰨣"
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct StorageSnapshot {
    pub disks: Vec<DiskHardware>,
    pub sidebar_cards: Vec<PartitionInfo>,
    pub mounted_ssh: HashMap<String, PathBuf>,
}

/// Cheap fingerprint of connected partitions/mounts/gvfs so idle polling avoids spawning lsblk!
pub fn storage_fingerprint() -> String {
    let parts = fs::read_to_string("/proc/partitions").unwrap_or_default();
    let mounts = fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    let mut gvfs_names: Vec<String> = fs::read_dir(gvfs_dir())
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    gvfs_names.sort();
    format!("{}|{}|{}", parts, mounts, gvfs_names.join(","))
}

pub fn scan_storage(ssh_bookmarks: &[SshBookmark]) -> StorageSnapshot {
    let temps = collect_drive_temps();
    let mount_opts_map = read_mount_options_map();
    let mut disks_map: HashMap<String, DiskHardware> = HashMap::new();
    let mut disk_order: Vec<String> = Vec::new();
    let mut raw_parts: Vec<HashMap<String, String>> = Vec::new();

    if let Ok(output) = Command::new("lsblk")
        .args([
            "-P",
            "-b",
            "-o",
            "NAME,PKNAME,LABEL,FSTYPE,SIZE,FSUSED,FSAVAIL,MOUNTPOINT,TRAN,MODEL,VENDOR,REV,SERIAL,PTTYPE,LOG-SEC,PHY-SEC,ROTA,DISC-MAX,RM,RO,TYPE,UUID,PARTUUID,PARTLABEL",
        ])
        .output()
    {
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            let fields = parse_lsblk_pairs(line);
            let name = fields.get("NAME").cloned().unwrap_or_default();
            let dev_type = fields.get("TYPE").cloned().unwrap_or_default();
            if name.is_empty()
                || name.starts_with("zram")
                || name.starts_with("loop")
                || name.starts_with("ram")
            {
                continue;
            }
            if dev_type == "disk" {
                let raw_model = fields
                    .get("MODEL")
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                let raw_vendor = fields
                    .get("VENDOR")
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                let transport = fields.get("TRAN").cloned().unwrap_or_default();
                let size_bytes = fields
                    .get("SIZE")
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0);
                let removable = fields.get("RM").is_some_and(|s| s == "1");
                let rotational = fields.get("ROTA").is_some_and(|s| s == "1");
                let disc_max = fields
                    .get("DISC-MAX")
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0);
                let log_sector = fields
                    .get("LOG-SEC")
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(512);
                let phy_sector = fields
                    .get("PHY-SEC")
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(512);
                let firmware = fields
                    .get("REV")
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                let serial = fields
                    .get("SERIAL")
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                let pttype = fields
                    .get("PTTYPE")
                    .map(|s| match s.as_str() {
                        "gpt" => "GPT".into(),
                        "dos" => "MBR (DOS)".into(),
                        other => other.to_uppercase(),
                    })
                    .unwrap_or_default();

                let sys_extra = read_block_sysfs_details(&name, &transport);
                let display_model = choose_best_model(&name, &raw_vendor, &raw_model, &sys_extra);
                let temp_c = temps.get(&name).copied().or_else(|| {
                    if name.starts_with("nvme") {
                        temps.get("nvme").copied()
                    } else {
                        None
                    }
                });

                let disk = DiskHardware {
                    name: name.clone(),
                    dev_path: format!("/dev/{name}"),
                    model: display_model,
                    vendor: if !sys_extra.usb_manufacturer.is_empty() {
                        sys_extra.usb_manufacturer
                    } else {
                        raw_vendor
                    },
                    firmware: if !firmware.is_empty() {
                        firmware
                    } else {
                        sys_extra.firmware
                    },
                    serial,
                    transport,
                    link_info: sys_extra.link_info,
                    pttype,
                    scheduler: sys_extra.scheduler,
                    rotational,
                    trim_supported: disc_max > 0,
                    log_sector,
                    phy_sector,
                    read_bytes_boot: sys_extra.read_bytes_boot,
                    written_bytes_boot: sys_extra.written_bytes_boot,
                    size_bytes,
                    removable,
                    temp_c,
                    partitions: Vec::new(),
                };
                disk_order.push(name.clone());
                disks_map.insert(name, disk);

                let fstype = fields.get("FSTYPE").cloned().unwrap_or_default();
                if !fstype.is_empty() && fstype != "swap" {
                    raw_parts.push(fields);
                }
            } else if dev_type == "part" || dev_type == "crypt" || dev_type == "lvm" {
                let fstype = fields.get("FSTYPE").cloned().unwrap_or_default();
                if fstype == "swap" {
                    continue;
                }
                raw_parts.push(fields);
            }
        }
    }

    let mut sidebar_cards: Vec<PartitionInfo> = Vec::new();
    for fields in raw_parts {
        let name = fields.get("NAME").cloned().unwrap_or_default();
        let pkname = fields.get("PKNAME").cloned().unwrap_or_default();
        let parent_key = if pkname.is_empty() {
            name.clone()
        } else {
            pkname.clone()
        };

        let (disk_model, parent_tran, parent_rm, parent_temp) = disks_map
            .get(&parent_key)
            .map(|d| (d.model.clone(), d.transport.clone(), d.removable, d.temp_c))
            .unwrap_or_else(|| (String::new(), String::new(), false, None));

        let fstype = fields.get("FSTYPE").cloned().unwrap_or_default();
        let mount_raw = fields.get("MOUNTPOINT").cloned().unwrap_or_default();
        let mountpoint = if mount_raw.is_empty() || mount_raw == "[SWAP]" {
            None
        } else {
            Some(PathBuf::from(&mount_raw))
        };
        let size_bytes = fields
            .get("SIZE")
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        let mut used_bytes = fields.get("FSUSED").and_then(|s| s.parse::<u64>().ok());
        let mut avail_bytes = fields.get("FSAVAIL").and_then(|s| s.parse::<u64>().ok());

        if let Some(mp) = &mountpoint {
            if used_bytes.is_none() || avail_bytes.is_none() {
                if let Some((used, avail)) = statvfs_usage(mp) {
                    used_bytes = Some(used);
                    avail_bytes = Some(avail);
                }
            }
        }

        let transport = fields
            .get("TRAN")
            .filter(|s| !s.is_empty())
            .cloned()
            .unwrap_or(parent_tran);
        let removable = fields.get("RM").is_some_and(|s| s == "1") || parent_rm;
        let read_only = fields.get("RO").is_some_and(|s| s == "1");
        let label = fields.get("LABEL").cloned().unwrap_or_default();
        let partlabel = fields.get("PARTLABEL").cloned().unwrap_or_default();
        let uuid = fields.get("UUID").cloned().unwrap_or_default();
        let partuuid = fields.get("PARTUUID").cloned().unwrap_or_default();
        let mount_opts = mountpoint
            .as_ref()
            .and_then(|mp| mount_opts_map.get(mp))
            .cloned()
            .unwrap_or_default();

        if fstype.is_empty() && mountpoint.is_none() {
            continue;
        }

        let pinfo = PartitionInfo {
            name: name.clone(),
            dev_path: format!("/dev/{name}"),
            parent_disk: parent_key.clone(),
            disk_model,
            transport,
            label,
            partlabel,
            fstype,
            uuid,
            partuuid,
            mount_opts,
            size_bytes,
            used_bytes,
            avail_bytes,
            mountpoint,
            removable,
            read_only,
            temp_c: parent_temp,
        };

        if !pinfo.is_system_boot() {
            sidebar_cards.push(pinfo.clone());
        }
        if let Some(disk) = disks_map.get_mut(&parent_key) {
            disk.partitions.push(pinfo);
        }
    }

    let mut disks = Vec::new();
    for key in disk_order {
        if let Some(d) = disks_map.remove(&key) {
            disks.push(d);
        }
    }

    // Sort disks: NVMe / internal first, then removable USB
    disks.sort_by(|a, b| a.removable.cmp(&b.removable).then_with(|| a.name.cmp(&b.name)));

    sidebar_cards.sort_by(|a, b| {
        let rank = |p: &PartitionInfo| -> u8 {
            if p.mountpoint.as_deref() == Some(Path::new("/")) {
                0
            } else if !p.removable && p.mountpoint.is_some() {
                1
            } else if p.removable && p.mountpoint.is_some() {
                2
            } else if p.removable {
                3
            } else {
                4
            }
        };
        rank(a)
            .cmp(&rank(b))
            .then_with(|| a.display_name().cmp(&b.display_name()))
    });

    let mut mounted_ssh = HashMap::new();
    for bm in ssh_bookmarks {
        if let Some(mp) = find_gvfs_sftp_mount(bm) {
            mounted_ssh.insert(bm.sftp_uri(), mp);
        }
    }

    StorageSnapshot {
        disks,
        sidebar_cards,
        mounted_ssh,
    }
}

struct BlockSysfsExtra {
    scheduler: String,
    link_info: String,
    firmware: String,
    usb_manufacturer: String,
    usb_product: String,
    read_bytes_boot: u64,
    written_bytes_boot: u64,
}

fn read_block_sysfs_details(dev_name: &str, transport: &str) -> BlockSysfsExtra {
    let base = PathBuf::from(format!("/sys/block/{dev_name}"));

    // Active I/O scheduler inside [brackets]
    let scheduler = fs::read_to_string(base.join("queue/scheduler"))
        .ok()
        .and_then(|s| {
            let start = s.find('[')?;
            let end = s[start + 1..].find(']')?;
            Some(s[start + 1..start + 1 + end].to_string())
        })
        .unwrap_or_default();

    let firmware = fs::read_to_string(base.join("device/firmware_rev"))
        .ok()
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    // Cumulative I/O sectors since boot (512B per sector in /sys/block/*/stat)
    let mut read_bytes_boot = 0u64;
    let mut written_bytes_boot = 0u64;
    if let Ok(stat) = fs::read_to_string(base.join("stat")) {
        let cols: Vec<&str> = stat.split_whitespace().collect();
        if cols.len() >= 7 {
            read_bytes_boot = cols[2].parse::<u64>().unwrap_or(0).saturating_mul(512);
            written_bytes_boot = cols[6].parse::<u64>().unwrap_or(0).saturating_mul(512);
        }
    }

    let mut link_info = String::new();
    let mut usb_manufacturer = String::new();
    let mut usb_product = String::new();

    if transport.eq_ignore_ascii_case("nvme") || dev_name.starts_with("nvme") {
        let spd = fs::read_to_string(base.join("device/device/current_link_speed"))
            .ok()
            .map(|s| s.trim().replace(" PCIe", ""))
            .unwrap_or_default();
        let width = fs::read_to_string(base.join("device/device/current_link_width"))
            .ok()
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        if !spd.is_empty() && !width.is_empty() {
            let pcie_gen = match spd.as_str() {
                "2.5 GT/s" => "PCIe Gen1",
                "5.0 GT/s" => "PCIe Gen2",
                "8.0 GT/s" => "PCIe Gen3",
                "16.0 GT/s" => "PCIe Gen4",
                "32.0 GT/s" => "PCIe Gen5",
                _ => "PCIe",
            };
            link_info = format!("{pcie_gen} x{width} ({spd})");
        }
    } else if transport.eq_ignore_ascii_case("usb") {
        // Walk up /sys/block/<dev>/device symlink to find USB speed/version/product
        if let Ok(canon) = fs::canonicalize(base.join("device")) {
            let mut cur = canon.as_path();
            for _ in 0..6 {
                let spd_path = cur.join("speed");
                let ver_path = cur.join("version");
                if spd_path.exists() && ver_path.exists() {
                    let spd = fs::read_to_string(&spd_path)
                        .unwrap_or_default()
                        .trim()
                        .to_string();
                    let ver = fs::read_to_string(&ver_path)
                        .unwrap_or_default()
                        .trim()
                        .to_string();
                    usb_manufacturer = fs::read_to_string(cur.join("manufacturer"))
                        .unwrap_or_default()
                        .trim()
                        .to_string();
                    usb_product = fs::read_to_string(cur.join("product"))
                        .unwrap_or_default()
                        .trim()
                        .to_string();
                    let spd_fmt = match spd.as_str() {
                        "12" => "12 Mbps".into(),
                        "480" => "480 Mbps".into(),
                        "5000" => "5 Gbps".into(),
                        "10000" => "10 Gbps".into(),
                        "20000" => "20 Gbps".into(),
                        other => format!("{other} Mbps"),
                    };
                    link_info = format!("USB {ver} · {spd_fmt}");
                    break;
                }
                let Some(parent) = cur.parent() else { break };
                cur = parent;
            }
        }
    }

    BlockSysfsExtra {
        scheduler,
        link_info,
        firmware,
        usb_manufacturer,
        usb_product,
        read_bytes_boot,
        written_bytes_boot,
    }
}

fn choose_best_model(
    dev_name: &str,
    raw_vendor: &str,
    raw_model: &str,
    sys: &BlockSysfsExtra,
) -> String {
    let generic = raw_model.is_empty()
        || raw_model.eq_ignore_ascii_case("productcode")
        || raw_model.eq_ignore_ascii_case("flash disk");
    if generic && !sys.usb_product.is_empty() {
        if !sys.usb_manufacturer.is_empty()
            && !sys
                .usb_product
                .to_lowercase()
                .contains(&sys.usb_manufacturer.to_lowercase())
        {
            return format!("{} {}", sys.usb_manufacturer, sys.usb_product);
        }
        return sys.usb_product.clone();
    }
    if !raw_model.is_empty() {
        if !raw_vendor.is_empty()
            && !raw_vendor.eq_ignore_ascii_case("vendorco")
            && !raw_vendor.eq_ignore_ascii_case("ata")
            && !raw_model.to_lowercase().contains(&raw_vendor.to_lowercase())
        {
            return format!("{raw_vendor} {raw_model}");
        }
        return raw_model.to_string();
    }
    dev_name.to_string()
}

fn read_mount_options_map() -> HashMap<PathBuf, String> {
    let mut map = HashMap::new();
    let Ok(raw) = fs::read_to_string("/proc/self/mounts") else {
        return map;
    };
    for line in raw.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() >= 4 {
            let mp = cols[1].replace("\\040", " ");
            let opts: Vec<&str> = cols[3].split(',').take(3).collect();
            map.insert(PathBuf::from(mp), opts.join(", "));
        }
    }
    map
}

pub fn mount_block_device(dev_path: &str) -> Result<PathBuf, String> {
    let out = Command::new("udisksctl")
        .args(["mount", "-b", dev_path, "--no-user-interaction"])
        .output()
        .map_err(|e| format!("Falha ao executar udisksctl: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        return Err(stderr.trim().to_string());
    }
    if let Some(idx) = stdout.find(" at ") {
        let rest = stdout[idx + 4..].trim().trim_end_matches('.');
        if !rest.is_empty() {
            return Ok(PathBuf::from(rest));
        }
    }
    if let Ok(q) = Command::new("lsblk")
        .args(["-no", "MOUNTPOINT", dev_path])
        .output()
    {
        let mp = String::from_utf8_lossy(&q.stdout).trim().to_string();
        if !mp.is_empty() {
            return Ok(PathBuf::from(mp));
        }
    }
    Err("Montado, mas ponto de montagem não encontrado".into())
}

pub fn unmount_block_device(dev_path: &str) -> Result<String, String> {
    let out = Command::new("udisksctl")
        .args(["unmount", "-b", dev_path, "--no-user-interaction"])
        .output()
        .map_err(|e| format!("Falha ao executar udisksctl: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(format!("{dev_path} desmontado com segurança"))
}

pub fn eject_block_device(dev_path: &str, parent_disk: &str) -> Result<String, String> {
    let _ = unmount_block_device(dev_path);
    let disk_dev = if parent_disk.starts_with("/dev/") {
        parent_disk.to_string()
    } else {
        format!("/dev/{parent_disk}")
    };
    let out = Command::new("udisksctl")
        .args(["power-off", "-b", &disk_dev, "--no-user-interaction"])
        .output()
        .map_err(|e| format!("Falha ao ejetar: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(format!("{disk_dev} ejetado com segurança"))
}

pub fn gvfs_dir() -> PathBuf {
    let uid = unsafe { libc::geteuid() };
    PathBuf::from(format!("/run/user/{uid}/gvfs"))
}

/// Detects if a path is inside a GVFS SFTP mount and returns (display_name, mount_root, subpath).
pub fn parse_gvfs_sftp_path(
    path: &Path,
    bookmarks: &[SshBookmark],
) -> Option<(String, PathBuf, PathBuf)> {
    let base = gvfs_dir();
    let rel = path.strip_prefix(&base).ok()?;
    let mut comps = rel.components();
    let first = comps.next()?.as_os_str().to_string_lossy().into_owned();
    if !first.starts_with("sftp:") {
        return None;
    }
    let mount_root = base.join(&first);
    let sub: PathBuf = comps.collect();

    let mut port=22u16;
    let mut host = String::new();
    let mut user = String::new();
    for tok in first.trim_start_matches("sftp:").split(',') {
        if let Some(raw)=tok.strip_prefix("port="){port=raw.parse().ok()?;} else if let Some(h) = tok.strip_prefix("host=") {
            host = h.to_string();
        } else if let Some(u) = tok.strip_prefix("user=") {
            user = u.to_string();
        }
    }

    let label = bookmarks
        .iter()
        .find(|b| b.host == host && (if b.port==0 {22}else{b.port})==port && (b.user.is_empty() || user.is_empty() || b.user == user))
        .map(|b| b.name.clone())
        .unwrap_or_else(|| {
            if !user.is_empty() && !host.is_empty() {
                format!("{user}@{host}")
            } else {
                host
            }
        });

    Some((label, mount_root, sub))
}

pub fn is_gvfs_path(path: &Path) -> bool {
    path.starts_with(gvfs_dir())
}

pub fn find_gvfs_sftp_mount(bm: &SshBookmark) -> Option<PathBuf> {
    let base = gvfs_dir();
    let entries = fs::read_dir(&base).ok()?;
    let host_key = format!("host={}", bm.host);
    let user_key = format!("user={}", bm.user);
    let port_key = format!("port={}", bm.port);

    for entry in entries.flatten() {
        let fname = entry.file_name().to_string_lossy().into_owned();
        if !fname.starts_with("sftp:") {
            continue;
        }
        let tokens: Vec<&str> = fname.trim_start_matches("sftp:").split(',').collect();
        let host_ok = tokens.iter().any(|t| *t == host_key);
        if !host_ok {
            continue;
        }
        let user_ok = bm.user.is_empty()
            || tokens.iter().any(|t| *t == user_key)
            || !tokens.iter().any(|t| t.starts_with("user="));
        let port_ok = if bm.port == 22 || bm.port == 0 {
            !tokens.iter().any(|t| t.starts_with("port=")) || tokens.contains(&"port=22")
        } else {
            tokens.iter().any(|t| *t == port_key)
        };
        if user_ok && port_ok {
            let root = entry.path();
            let sub = bm.remote_path.trim_start_matches('/');
            if sub.is_empty() {
                return Some(root);
            }
            let full = root.join(sub);
            return Some(if full.exists() { full } else { root });
        }
    }
    None
}

pub fn mount_ssh_bookmark(bm: &SshBookmark) -> Result<PathBuf, String> {
    if let Some(existing) = find_gvfs_sftp_mount(bm) {
        return Ok(existing);
    }
    let uri = bm.sftp_mount_uri();
    let out = Command::new("gio")
        .args(["mount", &uri])
        .output()
        .map_err(|e| format!("Falha ao executar gio mount: {e}"))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if !err.to_lowercase().contains("already mounted")
            && !err.to_lowercase().contains("já está montado")
        {
            return Err(if err.is_empty() {
                format!("Não foi possível conectar em {}", bm.display_target())
            } else {
                err
            });
        }
    }

    for _ in 0..16 {
        if let Some(mp) = find_gvfs_sftp_mount(bm) {
            return Ok(mp);
        }
        std::thread::sleep(std::time::Duration::from_millis(120));
    }
    Err(format!(
        "Montado, mas diretório GVFS não apareceu para {}",
        bm.display_target()
    ))
}

pub fn unmount_ssh_bookmark(bm: &SshBookmark) -> Result<String, String> {
    let uri = bm.sftp_mount_uri();
    let out = Command::new("gio")
        .args(["mount", "-u", &uri])
        .output()
        .map_err(|e| format!("Falha ao desmontar SSH: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(format!("{} desconectado", bm.name))
}

fn statvfs_usage(path: &Path) -> Option<(u64, u64)> {
    use std::ffi::CString;
    let cpath = CString::new(path.to_string_lossy().as_bytes()).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(cpath.as_ptr(), &mut st) };
    if rc != 0 {
        return None;
    }
    let frsize = if st.f_frsize > 0 { st.f_frsize } else { st.f_bsize };
    let total = st.f_blocks.saturating_mul(frsize);
    let free = st.f_bfree.saturating_mul(frsize);
    let avail = st.f_bavail.saturating_mul(frsize);
    Some((total.saturating_sub(free), avail))
}

fn collect_drive_temps() -> HashMap<String, f32> {
    let mut map = HashMap::new();
    let Ok(entries) = fs::read_dir("/sys/class/hwmon") else {
        return map;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        let name = fs::read_to_string(dir.join("name"))
            .unwrap_or_default()
            .trim()
            .to_lowercase();
        if name == "nvme" || name == "drivetemp" {
            if let Ok(raw) = fs::read_to_string(dir.join("temp1_input")) {
                if let Ok(mc) = raw.trim().parse::<i64>() {
                    let c = mc as f32 / 1000.0;
                    if name == "nvme" {
                        map.insert("nvme".to_string(), c);
                    }
                    if let Ok(blks) = fs::read_dir(dir.join("device/block")) {
                        for b in blks.flatten() {
                            map.insert(b.file_name().to_string_lossy().into_owned(), c);
                        }
                    }
                }
            }
        }
    }
    map
}

fn parse_lsblk_pairs(line: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let kstart = i;
        while i < bytes.len() && bytes[i] != b'=' {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let key = &line[kstart..i];
        i += 1;
        if i < bytes.len() && bytes[i] == b'"' {
            i += 1;
            let mut val = String::new();
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 3 < bytes.len() && bytes[i + 1] == b'x' {
                    if let Ok(hex) = u8::from_str_radix(&line[i + 2..i + 4], 16) {
                        val.push(hex as char);
                        i += 4;
                        continue;
                    }
                }
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    val.push(bytes[i + 1] as char);
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                let ch = line[i..].chars().next().unwrap_or(' ');
                val.push(ch);
                i += ch.len_utf8();
            }
            map.insert(key.to_string(), val);
        }
    }
    map
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteKind {
    Ssh,
    Ftp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteContext {
    pub kind: RemoteKind,
    pub host: String,
    pub label: String,
}

pub fn detect_remote_context(path: &Path, bookmarks: &[SshBookmark]) -> Option<RemoteContext> {
    if let Some((label, _bm, _sub)) = parse_gvfs_sftp_path(path, bookmarks) {
        return Some(RemoteContext {
            kind: RemoteKind::Ssh,
            host: label.clone(),
            label,
        });
    }
    let s = path.to_string_lossy();
    if let Some(after) = s.split("/gvfs/").nth(1) {
        let mount = after.split('/').next().unwrap_or("");
        if let Some(rest) = mount
            .strip_prefix("ftp:")
            .or_else(|| mount.strip_prefix("ftps:"))
        {
            let host = rest
                .split(',')
                .find_map(|kv| kv.strip_prefix("host="))
                .unwrap_or("servidor")
                .to_string();
            return Some(RemoteContext {
                kind: RemoteKind::Ftp,
                label: host.clone(),
                host,
            });
        }
        if let Some(rest) = mount.strip_prefix("sftp:") {
            let host = rest
                .split(',')
                .find_map(|kv| kv.strip_prefix("host="))
                .unwrap_or("servidor")
                .to_string();
            return Some(RemoteContext {
                kind: RemoteKind::Ssh,
                label: host.clone(),
                host,
            });
        }
    }
    if let Ok(mounts) = fs::read_to_string("/proc/mounts") {
        let mut best: Option<(usize, RemoteKind, String)> = None;
        for line in mounts.lines() {
            let mut cols = line.split_whitespace();
            let Some(source) = cols.next() else { continue };
            let Some(mp_raw) = cols.next() else { continue };
            let Some(fstype) = cols.next() else { continue };
            let kind = match fstype {
                "fuse.sshfs" => RemoteKind::Ssh,
                "fuse.curlftpfs" | "ftpfs" => RemoteKind::Ftp,
                _ => continue,
            };
            let mp = PathBuf::from(mp_raw.replace("\\040", " "));
            if path.starts_with(&mp) {
                let len = mp.as_os_str().len();
                if best.as_ref().is_none_or(|(bl, _, _)| len > *bl) {
                    let host = source
                        .split(':')
                        .next()
                        .unwrap_or(source)
                        .to_string();
                    best = Some((len, kind, host));
                }
            }
        }
        if let Some((_, kind, host)) = best {
            return Some(RemoteContext {
                kind,
                label: host.clone(),
                host,
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_remote_context_identifies_gvfs_sftp_and_ftp() {
        let bm = SshBookmark {
            name: "homelab".into(),
            user: "admin".into(),
            host: "10.0.0.5".into(),
            port: 22,
            remote_path: "/".into(),
        };
        let sftp = gvfs_dir().join("sftp:host=10.0.0.5,user=admin/srv");
        let r_ssh = detect_remote_context(&sftp, &[bm.clone()]).expect("ssh");
        assert_eq!(r_ssh.kind, RemoteKind::Ssh);
        assert_eq!(r_ssh.label, "homelab");

        let ftp = gvfs_dir().join("ftp:host=files.example.org,user=pub/releases");
        let r_ftp = detect_remote_context(&ftp, &[bm.clone()]).expect("ftp");
        assert_eq!(r_ftp.kind, RemoteKind::Ftp);
        assert_eq!(r_ftp.host, "files.example.org");

        let ftps = gvfs_dir().join("ftps:host=secure.example.org/data");
        let r_ftps = detect_remote_context(&ftps, &[bm]).expect("ftps");
        assert_eq!(r_ftps.kind, RemoteKind::Ftp);
        assert_eq!(r_ftps.host, "secure.example.org");

        assert!(detect_remote_context(Path::new("/tmp"), &[]).is_none());
    }

    #[test]
    fn parse_lsblk_pairs_decodes_hex_escapes() {
        let m = parse_lsblk_pairs(r#"NAME="sda1" LABEL="Meu\x20Disco" FSTYPE="vfat""#);
        assert_eq!(m.get("NAME").map(String::as_str), Some("sda1"));
        assert_eq!(m.get("LABEL").map(String::as_str), Some("Meu Disco"));
        assert_eq!(m.get("FSTYPE").map(String::as_str), Some("vfat"));
    }

    #[test]
    fn parse_gvfs_sftp_path_formats_bookmark_cleanly() {
        let bm = SshBookmark {
            name: "servidor".into(),
            user: "servidor".into(),
            host: "192.0.2.20".into(),
            port: 22,
            remote_path: "/".into(),
        };
        let mut alternate=bm.clone();
        alternate.port=2222;
        alternate.name="alternativo".into();
        let custom=gvfs_dir().join("sftp:host=192.0.2.20,user=servidor,port=2222/home/docs");
        assert_eq!(parse_gvfs_sftp_path(&custom,&[bm.clone(),alternate]).unwrap().0,"alternativo");
        let p = gvfs_dir().join("sftp:host=192.0.2.20,user=servidor/home/docs");
        let parsed = parse_gvfs_sftp_path(&p, &[bm]).unwrap();
        assert_eq!(parsed.0, "servidor");
        assert_eq!(parsed.2, PathBuf::from("home/docs"));
        assert!(is_gvfs_path(&p));
    }
}
