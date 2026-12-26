/*
 * fanbridge - C ABI du pont C++ vers le materiel (Super I/O, MSR, NVML).
 * Toutes les structures sont POD et copiees par l'appelant.
 */
#ifndef FB_API_H
#define FB_API_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define FB_API_VERSION 4u
#define FB_MAX_FANS 16
#define FB_MAX_TEMPS 24
#define FB_MAX_CHIPS 4
#define FB_NAME_LEN 48
#define FB_REPORT_LEN 4096

/* Backends */
#define FB_BACKEND_NVML 5u
#define FB_CAP_GPU 8u /* bits 8..15: minimum PWM, 16..23: maximum PWM */
#define FB_BACKEND_SIM 0u
#define FB_BACKEND_WINRING0 1u
#define FB_BACKEND_INPOUT 2u
#define FB_BACKEND_PAWNIO 3u

/* Etat du pont apres fb_init (fb_status) */
#define FB_STATUS_OK 0
#define FB_STATUS_NEED_ADMIN 1   /* pilote present mais processus non eleve */
#define FB_STATUS_NEED_DRIVER 2  /* aucun pilote d'acces materiel installe */
#define FB_STATUS_NO_SUPERIO 3   /* pilote actif mais aucun canal ventilateur detecte */
#define FB_STATUS_NOT_INIT 4

/* Capacites d'un ventilateur */
#define FB_CAP_CONTROL 1u
#define FB_CAP_RPM 2u
#define FB_CAP_READONLY 4u

/* Mode materiel */
#define FB_MODE_AUTO 0u
#define FB_MODE_MANUAL 1u

/* Types de capteur de temperature */
#define FB_TEMP_CPU 0u
#define FB_TEMP_GPU 1u
#define FB_TEMP_BOARD 2u

/* Codes de retour */
#define FB_OK 0
#define FB_ERR_ARG (-1)
#define FB_ERR_INIT (-2)
#define FB_ERR_FAN (-3)
#define FB_ERR_RO (-4)
#define FB_ERR_IO (-5)

typedef struct {
    int32_t id;
    int32_t chip_index;
    int32_t channel;
    uint32_t capabilities;
    float rpm;      /* tr/min, < 0 si inconnu */
    float pwm;      /* duty reellement applique en %, < 0 si inconnu (mode auto) */
    float pwm_set;  /* derniere consigne ecrite via le pont, < 0 si aucune */
    uint8_t mode;   /* FB_MODE_AUTO / FB_MODE_MANUAL */
    uint8_t reserved[3];
    char name[FB_NAME_LEN];
} fb_fan_t;

typedef struct {
    int32_t id;
    int32_t chip_index;
    float celsius;
    uint8_t kind; /* FB_TEMP_* */
    uint8_t reserved[3];
    char name[FB_NAME_LEN];
} fb_temp_t;

typedef struct {
    int32_t index;
    uint32_t flags;
    int32_t fan_count;
    int32_t temp_count;
    char name[FB_NAME_LEN];
    char driver[FB_NAME_LEN];
} fb_chip_t;

typedef struct {
    uint32_t api_version;
    uint8_t backend;
    uint8_t admin;
    uint16_t reserved0;
    int32_t chip_count;
    int32_t fan_count;
    int32_t temp_count;
    uint32_t poll_us;
    uint32_t reserved1;
    fb_chip_t chips[FB_MAX_CHIPS];
    fb_fan_t fans[FB_MAX_FANS];
    fb_temp_t temps[FB_MAX_TEMPS];
} fb_snapshot_t;

/* Initialise le pont (detection Super I/O, NVML, MSR). Retourne le backend utilise. */
int32_t fb_init(void);

/* Restaure le mode automatique d'origine sur tous les canaux et libere le materiel. */
void fb_shutdown(void);

/* Lit temperatures, tr/min et duty de tous les canaux. */
int32_t fb_poll(fb_snapshot_t* out);

/* Ecrit immediatement le duty (0..100) sur un canal (passage en manuel). */
int32_t fb_set_pwm(int32_t fan_id, float percent);

/* Restaure le mode automatique materiel d'origine sur un canal. */
int32_t fb_set_auto(int32_t fan_id);

/* Rapport texte de detection (tampon caller, longueur en octets). */
int32_t fb_identify(char* buffer, int32_t length);

/* Etat detaille apres fb_init : FB_STATUS_*. */
int32_t fb_status(void);

uint32_t fb_api_version(void);

#ifdef __cplusplus
}
#endif

#endif /* FB_API_H */
