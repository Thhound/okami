use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use crate::devices::{PartitionInfo, mount_block_device, unmount_block_device};
use crate::fs_ops::format_size;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatFs {
    Fat32,
    Exfat,
    Ext4,
    Ntfs,
}

impl FormatFs {
    pub fn label(self) -> &'static str {
        match self {
            Self::Fat32 => "FAT32",
            Self::Exfat => "exFAT",
            Self::Ext4 => "ext4",
            Self::Ntfs => "NTFS",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Fat32 => "Compatibilidade máxima (PS3, consoles, TVs; limite 4 GB/arquivo)",
            Self::Exfat => "Pen drives grandes (>4 GB/arquivo, Windows + Linux)",
            Self::Ext4 => "Nativo Linux (permissões POSIX, rápido e confiável)",
            Self::Ntfs => "Windows + Linux (arquivos grandes)",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ToolReport {
    pub title: String,
    pub subtitle: String,
    pub ok: bool,
    pub summary_pills: Vec<(String, String)>,
    pub output: String,
}

/// Runs `pkexec smartctl -H -A -i <disk>` and parses key SMART metrics.
pub fn run_smart_health(disk_dev: &str, model: &str) -> ToolReport {
    let out = Command::new("pkexec")
        .args(["smartctl", "-H", "-A", "-i", disk_dev])
        .output();

    let Ok(out) = out else {
        return ToolReport {
            title: format!("Saúde SMART · {model}"),
            subtitle: disk_dev.to_string(),
            ok: false,
            summary_pills: Vec::new(),
            output: "Não foi possível executar pkexec smartctl.".into(),
        };
    };

    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let combined = if stderr.trim().is_empty() {
        stdout.clone()
    } else if stdout.trim().is_empty() {
        stderr.clone()
    } else {
        format!("{stdout}\n{stderr}")
    };

    if combined.to_lowercase().contains("dismissed")
        || combined.to_lowercase().contains("not authorized")
    {
        return ToolReport {
            title: format!("Saúde SMART · {model}"),
            subtitle: disk_dev.to_string(),
            ok: false,
            summary_pills: Vec::new(),
            output: "Autenticação cancelada pelo usuário.".into(),
        };
    }

    let mut pills: Vec<(String, String)> = Vec::new();
    let mut passed = false;

    for line in stdout.lines() {
        let t = line.trim();
        let low = t.to_lowercase();
        if low.contains("overall-health") || low.contains("health status:") {
            if let Some((_, rhs)) = t.split_once(':') {
                let v = rhs.trim();
                passed = v.eq_ignore_ascii_case("passed") || v.eq_ignore_ascii_case("ok");
                pills.push(("SAÚDE".into(), v.to_string()));
            }
        } else if t.starts_with("Temperature:") {
            if let Some((_, rhs)) = t.split_once(':') {
                pills.push(("TEMPERATURA".into(), rhs.trim().to_string()));
            }
        } else if t.starts_with("Percentage Used:") {
            if let Some((_, rhs)) = t.split_once(':') {
                pills.push(("DESGASTE".into(), rhs.trim().to_string()));
            }
        } else if t.starts_with("Available Spare:") {
            if let Some((_, rhs)) = t.split_once(':') {
                pills.push(("RESERVA".into(), rhs.trim().to_string()));
            }
        } else if t.starts_with("Power On Hours:") {
            if let Some((_, rhs)) = t.split_once(':') {
                pills.push(("HORAS LIGADO".into(), rhs.trim().to_string()));
            }
        } else if t.starts_with("Power Cycles:") {
            if let Some((_, rhs)) = t.split_once(':') {
                pills.push(("CICLOS".into(), rhs.trim().to_string()));
            }
        } else if t.starts_with("Data Units Written:") {
            if let Some((_, rhs)) = t.split_once(':') {
                let val = extract_brackets(rhs).unwrap_or_else(|| rhs.trim().to_string());
                pills.push(("TOTAL GRAVADO".into(), val));
            }
        } else if t.starts_with("Data Units Read:") {
            if let Some((_, rhs)) = t.split_once(':') {
                let val = extract_brackets(rhs).unwrap_or_else(|| rhs.trim().to_string());
                pills.push(("TOTAL LIDO".into(), val));
            }
        } else if t.starts_with("Media and Data Integrity Errors:") {
            if let Some((_, rhs)) = t.split_once(':') {
                pills.push(("ERROS MÍDIA".into(), rhs.trim().to_string()));
            }
        } else if t.starts_with("194 Temperature_Celsius") || t.starts_with("190 Airflow_Temperature")
        {
            if let Some(last) = t.split_whitespace().last() {
                pills.push(("TEMPERATURA".into(), format!("{last} °C")));
            }
        } else if t.starts_with("9 Power_On_Hours") {
            if let Some(last) = t.split_whitespace().last() {
                pills.push(("HORAS LIGADO".into(), format!("{last} h")));
            }
        } else if t.starts_with("5 Reallocated_Sector_Ct") {
            if let Some(last) = t.split_whitespace().last() {
                pills.push(("SETORES REALOC.".into(), last.to_string()));
            }
        }
    }

    let smart_unsupported = combined.to_lowercase().contains("unknown usb bridge")
        || combined.to_lowercase().contains("unable to detect device type")
        || combined.to_lowercase().contains("smart support is: unavailable");
    if smart_unsupported && pills.is_empty() {
        pills.push(("STATUS".into(), "SMART não suportado neste adaptador USB".into()));
    }

    // smartctl uses bitmask exit codes; bit 0/1 = command/open error
    let code = out.status.code().unwrap_or(1);
    let ok = passed || (code == 0 && !smart_unsupported);

    ToolReport {
        title: format!("Saúde SMART · {model}"),
        subtitle: disk_dev.to_string(),
        ok,
        summary_pills: pills,
        output: combined.trim().to_string(),
    }
}

/// Triggers a SMART short self-test (~2 min) and reads recent self-test log.
pub fn run_smart_short_test(disk_dev: &str, model: &str) -> ToolReport {
    let out = Command::new("pkexec")
        .args(["smartctl", "-t", "short", disk_dev])
        .output();

    let Ok(out) = out else {
        return ToolReport {
            title: format!("Auto-teste SMART · {model}"),
            subtitle: disk_dev.to_string(),
            ok: false,
            summary_pills: Vec::new(),
            output: "Não foi possível executar smartctl.".into(),
        };
    };

    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let mut combined = if stderr.trim().is_empty() {
        stdout
    } else {
        format!("{stdout}\n{stderr}")
    };

    if out.status.success() {
        if let Ok(log) = Command::new("pkexec")
            .args(["smartctl", "-l", "selftest", disk_dev])
            .output()
        {
            let log_txt = String::from_utf8_lossy(&log.stdout);
            if !log_txt.trim().is_empty() {
                combined.push_str("\n\n--- Histórico de Auto-testes ---\n");
                combined.push_str(log_txt.trim());
            }
        }
    }

    ToolReport {
        title: format!("Auto-teste SMART Rápido · {model}"),
        subtitle: disk_dev.to_string(),
        ok: out.status.success(),
        summary_pills: vec![(
            "ESTADO".into(),
            if out.status.success() {
                "Teste iniciado (~2 min)".into()
            } else {
                "Não suportado / Falhou".into()
            },
        )],
        output: combined.trim().to_string(),
    }
}

/// Safe non-destructive sequential Read/Write speed benchmark on a mounted partition!
pub fn run_speed_benchmark(part: &PartitionInfo) -> ToolReport {
    let title = format!("Teste de Velocidade · {}", part.display_name());
    let Some(mp) = &part.mountpoint else {
        return ToolReport {
            title,
            subtitle: part.dev_path.clone(),
            ok: false,
            summary_pills: Vec::new(),
            output: "Monte a partição primeiro para rodar o teste de velocidade.".into(),
        };
    };

    // Choose safe temp directory: for "/" use ~/.cache so non-root can write cleanly!
    let test_dir = if mp == Path::new("/") {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        PathBuf::from(home).join(".cache")
    } else {
        mp.clone()
    };

    // Use 64 MiB on fast internal drives, 24 MiB on removable USB (respects free space!)
    let target_mb: usize = if part.removable { 24 } else { 64 };
    let target_bytes = (target_mb as u64) * 1024 * 1024;
    if let Some(avail) = part.avail_bytes {
        if avail < target_bytes.saturating_mul(2) {
            return ToolReport {
                title,
                subtitle: part.dev_path.clone(),
                ok: false,
                summary_pills: Vec::new(),
                output: format!(
                    "Espaço livre insuficiente para o arquivo de teste ({} MB necessários).",
                    target_mb * 2
                ),
            };
        }
    }

    let tmp_path = test_dir.join(format!(".tana_bench_{}.tmp", std::process::id()));
    let block = vec![0xA5u8; 1024 * 1024]; // 1 MiB chunk

    // 1. Sequential Write + sync_all (flushes page cache to real storage!)
    let t_write_start = Instant::now();
    let write_res = (|| -> Result<(), String> {
        let mut f = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(&tmp_path)
            .map_err(|e| format!("Sem permissão de escrita em {}: {e}", test_dir.display()))?;
        for _ in 0..target_mb {
            f.write_all(&block)
                .map_err(|e| format!("Erro durante escrita: {e}"))?;
        }
        f.sync_all()
            .map_err(|e| format!("Erro durante sync de disco: {e}"))?;
        Ok(())
    })();

    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return ToolReport {
            title,
            subtitle: part.dev_path.clone(),
            ok: false,
            summary_pills: Vec::new(),
            output: e,
        };
    }
    let write_secs = t_write_start.elapsed().as_secs_f64().max(0.001);
    let write_mb_s = target_mb as f64 / write_secs;

    // 2. Drop file cache with posix_fadvise(POSIX_FADV_DONTNEED) before measuring true sequential Read!
    let t_read_start = Instant::now();
    let read_res = (|| -> Result<usize, String> {
        use std::os::unix::io::AsRawFd;
        let mut f = fs::File::open(&tmp_path).map_err(|e| format!("Erro ao abrir leitura: {e}"))?;
        unsafe {
            libc::posix_fadvise(f.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED);
        }
        let mut buf = vec![0u8; 1024 * 1024];
        let mut total = 0usize;
        loop {
            let n = f.read(&mut buf).map_err(|e| format!("Erro leitura: {e}"))?;
            if n == 0 {
                break;
            }
            total += n;
        }
        Ok(total)
    })();

    let _ = fs::remove_file(&tmp_path);

    let read_secs = t_read_start.elapsed().as_secs_f64().max(0.001);
    let read_mb_s = match read_res {
        Ok(bytes) => (bytes as f64 / (1024.0 * 1024.0)) / read_secs,
        Err(e) => {
            return ToolReport {
                title,
                subtitle: part.dev_path.clone(),
                ok: false,
                summary_pills: Vec::new(),
                output: e,
            };
        }
    };

    ToolReport {
        title,
        subtitle: format!("{} ({})", part.dev_path, mp.display()),
        ok: true,
        summary_pills: vec![
            ("LEITURA SEQ.".into(), format!("{read_mb_s:.1} MB/s")),
            ("ESCRITA SEQ.".into(), format!("{write_mb_s:.1} MB/s")),
            ("BLOCO DE TESTE".into(), format!("{target_mb} MiB")),
        ],
        output: format!(
            "Teste sequencial não-destrutivo concluído em {}:\n\
             • Arquivo temporário: {} MiB (com fsync + fadvise DONTNEED, removido ao final)\n\
             • Escrita real (com sync): {:.1} MB/s ({:.2} s)\n\
             • Leitura sequencial:      {:.1} MB/s ({:.2} s)\n\
             • Sistema de arquivos:     {}\n\
             • Barramento:              {}",
            test_dir.display(),
            target_mb,
            write_mb_s,
            write_secs,
            read_mb_s,
            read_secs,
            part.fstype,
            part.bus_badge()
        ),
    }
}

/// Runs `pkexec fstrim -v <mountpoint>` for SSD/NVMe partitions.
pub fn run_fstrim(mountpoint: &Path, label: &str) -> ToolReport {
    let mp_str = mountpoint.to_string_lossy().into_owned();
    let out = Command::new("pkexec")
        .args(["fstrim", "-v", &mp_str])
        .output();

    match out {
        Ok(o) => {
            let stdout = String::from_utf8_lossy(&o.stdout).trim().to_string();
            let stderr = String::from_utf8_lossy(&o.stderr).trim().to_string();
            let text = if stderr.is_empty() {
                stdout.clone()
            } else if stdout.is_empty() {
                stderr
            } else {
                format!("{stdout}\n{stderr}")
            };
            ToolReport {
                title: format!("TRIM (SSD/NVMe) · {label}"),
                subtitle: mp_str,
                ok: o.status.success(),
                summary_pills: vec![(
                    "RESULTADO".into(),
                    if o.status.success() {
                        "TRIM concluído".into()
                    } else {
                        "Falhou / Não suportado".into()
                    },
                )],
                output: text,
            }
        }
        Err(e) => ToolReport {
            title: format!("TRIM · {label}"),
            subtitle: mp_str,
            ok: false,
            summary_pills: Vec::new(),
            output: format!("Erro ao executar fstrim: {e}"),
        },
    }
}

/// Safe read-only filesystem integrity check (`fsck -n`).
/// For removable non-root partitions, unmounts cleanly before checking and remounts after!
pub fn run_fsck_check(part: &PartitionInfo) -> ToolReport {
    let title = format!("Verificar Integridade · {}", part.display_name());
    let was_mounted = part.mountpoint.is_some();
    let can_umount = part.can_unmount();
    let mut notes = String::new();

    if was_mounted && can_umount {
        if let Err(e) = unmount_block_device(&part.dev_path) {
            return ToolReport {
                title,
                subtitle: part.dev_path.clone(),
                ok: false,
                summary_pills: Vec::new(),
                output: format!("Não foi possível desmontar antes da verificação: {e}"),
            };
        }
        notes.push_str("Partição desmontada temporariamente para verificação segura.\n");
    }

    let args: Vec<&str> = match part.fstype.as_str() {
        "ext4" | "ext3" | "ext2" => vec!["e2fsck", "-f", "-n", &part.dev_path],
        "vfat" | "fat32" | "fat16" => vec!["fsck.fat", "-n", "-v", &part.dev_path],
        "exfat" => vec!["fsck.exfat", "-n", &part.dev_path],
        _ => vec!["fsck", "-n", &part.dev_path],
    };

    let out = Command::new("pkexec").args(&args).output();

    if was_mounted && can_umount {
        match mount_block_device(&part.dev_path) {
            Ok(mp) => notes.push_str(&format!("Remontada em {}.\n", mp.display())),
            Err(e) => notes.push_str(&format!("Aviso ao remontar: {e}\n")),
        }
    }

    match out {
        Ok(o) => {
            let stdout = String::from_utf8_lossy(&o.stdout).trim().to_string();
            let stderr = String::from_utf8_lossy(&o.stderr).trim().to_string();
            let ok = o.status.success();
            let body = format!("{notes}\n{stdout}\n{stderr}").trim().to_string();
            ToolReport {
                title,
                subtitle: format!("{} · {}", part.dev_path, part.fstype),
                ok,
                summary_pills: vec![
                    ("SISTEMA".into(), part.fstype.clone()),
                    (
                        "STATUS".into(),
                        if ok {
                            "Sem erros detectados".into()
                        } else {
                            "Avisos ou erros encontrados".into()
                        },
                    ),
                ],
                output: body,
            }
        }
        Err(e) => ToolReport {
            title,
            subtitle: part.dev_path.clone(),
            ok: false,
            summary_pills: Vec::new(),
            output: format!("Erro ao executar fsck: {e}"),
        },
    }
}

/// Safely formats a NON-SYSTEM partition (hard-blocked for "/" and "/boot"!).
pub fn run_format_partition(
    part: &PartitionInfo,
    fs_kind: FormatFs,
    raw_label: &str,
) -> ToolReport {
    let title = format!("Formatar {} ({})", part.dev_path, fs_kind.label());

    // Hard safety guard: NEVER allow formatting system root or boot partitions!
    if part.mountpoint.as_deref() == Some(Path::new("/")) || part.is_system_boot() {
        return ToolReport {
            title,
            subtitle: part.dev_path.clone(),
            ok: false,
            summary_pills: vec![("BLOQUEADO".into(), "Partição do sistema protegida".into())],
            output: "Operação bloqueada por segurança: não é permitido formatar / ou /boot.".into(),
        };
    }

    if part.mountpoint.is_some() {
        if let Err(e) = unmount_block_device(&part.dev_path) {
            return ToolReport {
                title,
                subtitle: part.dev_path.clone(),
                ok: false,
                summary_pills: Vec::new(),
                output: format!("Falha ao desmontar antes de formatar: {e}"),
            };
        }
    }

    let label = raw_label.trim();
    let mut cmd = Command::new("pkexec");
    match fs_kind {
        FormatFs::Fat32 => {
            cmd.args(["mkfs.vfat", "-F", "32"]);
            if !label.is_empty() {
                let fat_lbl: String = label.chars().take(11).collect();
                cmd.args(["-n", &fat_lbl]);
            }
            cmd.arg(&part.dev_path);
        }
        FormatFs::Exfat => {
            cmd.arg("mkfs.exfat");
            if !label.is_empty() {
                let ex_lbl: String = label.chars().take(15).collect();
                cmd.args(["-L", &ex_lbl]);
            }
            cmd.arg(&part.dev_path);
        }
        FormatFs::Ext4 => {
            cmd.args(["mkfs.ext4", "-F"]);
            if !label.is_empty() {
                let e4_lbl: String = label.chars().take(16).collect();
                cmd.args(["-L", &e4_lbl]);
            }
            cmd.arg(&part.dev_path);
        }
        FormatFs::Ntfs => {
            cmd.args(["mkfs.ntfs", "-Q", "-F"]);
            if !label.is_empty() {
                let n_lbl: String = label.chars().take(32).collect();
                cmd.args(["-L", &n_lbl]);
            }
            cmd.arg(&part.dev_path);
        }
    }

    let out = cmd.output();
    match out {
        Ok(o) => {
            let stdout = String::from_utf8_lossy(&o.stdout).trim().to_string();
            let stderr = String::from_utf8_lossy(&o.stderr).trim().to_string();
            let mut log = format!("{stdout}\n{stderr}").trim().to_string();
            let ok = o.status.success();
            if ok {
                std::thread::sleep(std::time::Duration::from_millis(450));
                match mount_block_device(&part.dev_path) {
                    Ok(mp) => log.push_str(&format!("\n\n✓ Montado automaticamente em {}", mp.display())),
                    Err(e) => log.push_str(&format!("\n\nFormatado com sucesso (monte clicando no card: {e})")),
                }
            }
            ToolReport {
                title,
                subtitle: format!("{} · {}", part.dev_path, format_size(part.size_bytes)),
                ok,
                summary_pills: vec![
                    ("FORMATO".into(), fs_kind.label().into()),
                    (
                        "RÓTULO".into(),
                        if label.is_empty() {
                            "(sem rótulo)".into()
                        } else {
                            label.to_string()
                        },
                    ),
                    (
                        "STATUS".into(),
                        if ok { "Concluído".into() } else { "Falhou".into() },
                    ),
                ],
                output: log,
            }
        }
        Err(e) => ToolReport {
            title,
            subtitle: part.dev_path.clone(),
            ok: false,
            summary_pills: Vec::new(),
            output: format!("Erro ao executar mkfs: {e}"),
        },
    }
}

fn extract_brackets(s: &str) -> Option<String> {
    let a = s.find('[')?;
    let b = s[a + 1..].find(']')?;
    Some(s[a + 1..a + 1 + b].trim().to_string())
}
