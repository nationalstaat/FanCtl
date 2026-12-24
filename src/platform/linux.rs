//! Integration Linux (Arch / Omarchy) : acces PWM via hwmon et regle udev pour le groupe wheel.

use std::process::Command;

/// Regle installee dans /etc/udev/rules.d/70-fanctl.rules (identique a packaging/linux/70-fanctl.rules).
/// Les attributs sysfs ne sont pas des noeuds de peripherique : GROUP=/MODE= sont sans effet,
/// il faut un RUN+ qui change groupe et droits sur les fichiers pwm* et pwm*_enable.
const UDEV_RULE: &str = "\
# FanCtl : autorise le groupe wheel a piloter les canaux PWM exposes par hwmon.
SUBSYSTEM==\"hwmon\", ACTION==\"add|change\", RUN+=\"/bin/sh -c 'for f in /sys$env{DEVPATH}/pwm[0-9]* /sys$env{DEVPATH}/pwm[0-9]*_enable; do [ -e $$f ] && chgrp wheel $$f && chmod g+rw $$f; done; true'\"
";

extern "C" {
    fn geteuid() -> u32;
}

/// Vrai si le processus tourne en root (pas de relance automatique sous Linux).
pub fn is_elevated() -> bool {
    unsafe { geteuid() == 0 }
}

/// Sous Linux, pas d'auto-elevation : l'acces PWM passe par la regle udev (groupe wheel).
pub fn ensure_elevated() {}

/// Installe la regle udev via pkexec, recharge les regles et declenche les evenements hwmon.
pub fn install_udev_rule() -> Result<(), String> {
    let tmp = std::env::temp_dir().join(format!("70-fanctl-{}.rules", std::process::id()));
    std::fs::write(&tmp, UDEV_RULE).map_err(|e| format!("Écriture de la règle udev impossible : {e}"))?;
    let tmp_arg = tmp.to_string_lossy().replace('\'', "'\\''");
    let script = format!(
        "install -Dm644 '{tmp_arg}' /etc/udev/rules.d/70-fanctl.rules \
         && udevadm control --reload-rules \
         && udevadm trigger --subsystem-match=hwmon --action=change \
         && udevadm settle --timeout=5"
    );
    let output = Command::new("pkexec").args(["sh", "-c", &script]).output();
    let _ = std::fs::remove_file(&tmp);
    match output {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => {
            let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
            if err.is_empty() {
                Err(format!("Échec de pkexec (code {:?})", o.status.code()))
            } else {
                Err(format!("Échec de l'installation de la règle udev : {err}"))
            }
        }
        Err(e) => Err(format!("Impossible de lancer pkexec (paquet polkit) : {e}")),
    }
}

pub fn admin_label(ok: bool) -> &'static str {
    if ok {
        "Accès PWM"
    } else {
        "Sans accès PWM"
    }
}

pub fn driver_label() -> &'static str {
    "Backend"
}

pub fn readonly_hint() -> &'static str {
    "Canal en lecture seule : droits insuffisants sur le PWM (règle udev) ou canal fixe."
}

pub fn msg_need_admin() -> &'static str {
    "Accès PWM refusé par le noyau : les canaux hwmon appartiennent à root. Autorisez l'accès pour piloter les ventilateurs (règle udev, groupe wheel)."
}

pub fn msg_need_driver() -> &'static str {
    "Aucun canal PWM exposé par hwmon. Chargez le module noyau du contrôleur (nct6775, it87, asus-ec-sensors…) puis relancez l'analyse."
}

pub fn msg_no_superio() -> &'static str {
    "Canaux PWM détectés, mais aucun contrôleur compatible. Consultez le rapport."
}

pub fn msg_fallback() -> &'static str {
    "Contrôle matériel indisponible : mode simulation actif."
}

pub fn msg_unreachable() -> &'static str {
    "Pont hwmon injoignable : /sys/class/hwmon inaccessible."
}

pub fn msg_empty_fans() -> &'static str {
    "Aucun canal PWM hwmon : vérifiez les modules noyau ou consultez le rapport d'identification."
}
