/* Thin, stable C ABI over libVescCan.
 *
 * Rust never sees libVescCan's struct layouts (packing and enum sizes differ
 * between compilers); it only exchanges arrays of doubles whose order matches
 * the field order in src/vesc.rs.
 */
#include <libVescCan/VESC.h>

/* Devices whose meaning of the generic frames is known. The library leaves
 * those bytes opaque. Must match the constants in src/vesc.rs. */
#define HOTSWAP_ID 0x92
#define ANALOG_MUX_ID 0xA0

#define HOTSWAP_CONTROL (VESC_HOTSWAP_CONFIG_MASK_LEFT_HS | VESC_HOTSWAP_CONFIG_MASK_CENTER_HS | \
    VESC_HOTSWAP_CONFIG_MASK_RIGHT_HS | VESC_HOTSWAP_CONFIG_MASK_AUTO | VESC_HOTSWAP_CONFIG_MASK_S2)
#define HOTSWAP_RESETS (VESC_HOTSWAP_CONFIG_MASK_RESET_LEFT | \
    VESC_HOTSWAP_CONFIG_MASK_RESET_CENTER | VESC_HOTSWAP_CONFIG_MASK_RESET_RIGHT)
#define HOTSWAP_RESETS_SHIFT 5
#define GET(byte, mask, shift) (((byte) & (mask)) >> (shift))
#define PUT(i, mask, shift) ((uint8_t)(((unsigned)in[i] << (shift)) & (mask)))

#define DECODE(type, fn) type v; memset(&v, 0, sizeof v); if (!fn(&v, &raw)) return -1
#define BEGIN(type) { type v; memset(&v, 0, sizeof v); v.vescID = id;
#define END(fn) if (!fn(&raw, &v)) return -1; } break
#define F(i) ((float)in[i])
#define U8(i) ((uint8_t)in[i])

/* Returns the number of decoded fields, or -1. `data` must hold 8 bytes and
 * `out` 10 doubles. The caller has already validated the length. */
int vcs_decode(uint8_t command, uint8_t id, const uint8_t *data, uint8_t len, double *out)
{
    VESC_RawFrame raw;
    memset(&raw, 0, sizeof raw);
    raw.vescID = id;
    raw.command = command;
    raw.can_dlc = len;
    memcpy(raw.rawData, data, VESC_CAN_DLEN_MAX);

    switch (command) {
    case VESC_COMMAND_SET_DUTY:
    case VESC_COMMAND_SET_CURRENT:
    case VESC_COMMAND_SET_CURRENT_BRAKE:
    case VESC_COMMAND_SET_RPM:
    case VESC_COMMAND_SET_POS:
    case VESC_COMMAND_SET_CURRENT_REL:
    case VESC_COMMAND_SET_CURRENT_BRAKE_REL:
    case VESC_COMMAND_SET_CURRENT_HANDBRAKE:
    case VESC_COMMAND_SET_CURRENT_HANDBRAKE_REL: {
        DECODE(VESC_CommandFrame, VESC_convertRawToCmd);
        out[0] = v.commandData;
        return 1;
    }
    case VESC_COMMAND_SET_ORIGIN: {
        DECODE(VESC_CommandFrame, VESC_convertRawToCmd);
        out[0] = v.commandDataExB;
        return 1;
    }
    case VESC_COMMAND_SET_POS_SPEED_LOOP: {
        DECODE(VESC_CommandFrame, VESC_convertRawToCmd);
        out[0] = v.commandDataEx_0;
        out[1] = v.commandDataEx_1;
        out[2] = v.commandDataEx_2;
        return 3;
    }
    case VESC_COMMAND_STATUS_1: {
        DECODE(VESC_Status_1, VESC_convertRawToStatus1);
        out[0] = v.erpm; out[1] = v.current; out[2] = v.dutyCycle;
        return 3;
    }
    case VESC_COMMAND_STATUS_2: {
        DECODE(VESC_Status_2, VESC_convertRawToStatus2);
        out[0] = v.apmHours; out[1] = v.apmHoursChg;
        return 2;
    }
    case VESC_COMMAND_STATUS_3: {
        DECODE(VESC_Status_3, VESC_convertRawToStatus3);
        out[0] = v.wattHours; out[1] = v.wattHoursChg;
        return 2;
    }
    case VESC_COMMAND_STATUS_4: {
        DECODE(VESC_Status_4, VESC_convertRawToStatus4);
        out[0] = v.tempFet; out[1] = v.tempMotor; out[2] = v.currentIn; out[3] = v.pidPos;
        return 4;
    }
    case VESC_COMMAND_STATUS_5: {
        DECODE(VESC_Status_5, VESC_convertRawToStatus5);
        out[0] = v.tachometer; out[1] = v.voltsIn;
        return 2;
    }
    case VESC_COMMAND_STATUS_6: {
        DECODE(VESC_Status_6, VESC_convertRawToStatus6);
        out[0] = v.adc1; out[1] = v.adc2; out[2] = v.adc3; out[3] = v.ppm;
        return 4;
    }
    case VESC_COMMAND_STATUS_7: {
        DECODE(VESC_Status_7, VESC_convertRawToStatus7);
        out[0] = v.precisePos;
        return 1;
    }
    case VESC_COMMAND_STATUS_8: {
        DECODE(VESC_Status_8, VESC_convertRawToStatus8);
        out[0] = v.weightA; out[1] = v.weightB; out[2] = v.weightC;
        out[3] = v.ph; out[4] = v.distance;
        return 5;
    }
    case VESC_COMMAND_STATUS_9: {
        DECODE(VESC_Status_9, VESC_convertRawToStatus9);
        out[0] = v.voltage; out[1] = v.current; out[2] = v.temperature; out[3] = v.charge;
        out[4] = v.minutesToTarget; out[5] = v.batteryStatus; out[6] = v.safetyStatus;
        return 7;
    }
    case VESC_COMMAND_STATUS_10: {
        DECODE(VESC_Status_10, VESC_convertRawToStatus10);
        out[0] = v.communicationState; out[1] = v.controlMode;
        return 2;
    }
    case VESC_COMMAND_SET_CONFIG: {
        DECODE(VESC_SetConfig, VESC_convertRawToSetConfig);
        if (id == HOTSWAP_ID) {
            uint8_t flags = v.data[VESC_HOTSWAP_CONFIG_FLAGS_BYTE];
            out[0] = flags & HOTSWAP_CONTROL;
            out[1] = GET(flags, HOTSWAP_RESETS, HOTSWAP_RESETS_SHIFT);
            out[2] = v.data[VESC_HOTSWAP_CONFIG_EFUSE_BYTE];
            return 3;
        }
        if (id == ANALOG_MUX_ID) {
            out[0] = v.data[0] & VESC_MUX_SETTINGS_STATE_MASK;
            out[1] = GET(v.data[0], VESC_MUX_SETTINGS_MODE_MASK, VESC_MUX_SETTINGS_MODE_SHIFT);
            out[2] = v.data[1] & VESC_MUX_VTX_POWER_MASK;
            out[3] = GET(v.data[1], VESC_MUX_VTX_BAND_MASK, VESC_MUX_VTX_BAND_SHIFT);
            out[4] = GET(v.data[1], VESC_MUX_VTX_CHANNEL_MASK, VESC_MUX_VTX_CHANNEL_SHIFT);
            return 5;
        }
        out[0] = v.data[0]; out[1] = v.data[1];
        return 2;
    }
    case VESC_COMMAND_STATUS_13: {
        DECODE(VESC_Status_13, VESC_convertRawToStatus13);
        if (id == HOTSWAP_ID) {
            const uint8_t *d = v.data;
            out[0] = d[VESC_HOTSWAP_STATUS_13_HS_BYTE];
            out[1] = d[VESC_HOTSWAP_STATUS_13_EFUSE_BYTE];
            out[2] = d[VESC_HOTSWAP_STATUS_13_RESISTOR_TEMP_BYTE];
            out[3] = d[VESC_HOTSWAP_STATUS_13_LEFT_NUMBER_BYTE];
            out[4] = d[VESC_HOTSWAP_STATUS_13_CENTER_NUMBER_BYTE];
            out[5] = d[VESC_HOTSWAP_STATUS_13_RIGHT_NUMBER_BYTE];
            out[6] = GET(d[VESC_HOTSWAP_CONTROLLER_STATE_BYTE],
                VESC_HOTSWAP_CONTROLLER_STATE_MASK, VESC_HOTSWAP_CONTROLLER_STATE_SHIFT);
            out[7] = GET(d[VESC_HOTSWAP_LEFT_STATE_BYTE],
                VESC_HOTSWAP_LEFT_STATE_MASK, VESC_HOTSWAP_LEFT_STATE_SHIFT);
            out[8] = GET(d[VESC_HOTSWAP_CENTER_STATE_BYTE],
                VESC_HOTSWAP_CENTER_STATE_MASK, VESC_HOTSWAP_CENTER_STATE_SHIFT);
            out[9] = GET(d[VESC_HOTSWAP_RIGHT_STATE_BYTE],
                VESC_HOTSWAP_RIGHT_STATE_MASK, VESC_HOTSWAP_RIGHT_STATE_SHIFT);
            return 10;
        }
        for (int i = 0; i < VESC_CAN_STATUS_13_DLEN; i++) out[i] = v.data[i];
        return VESC_CAN_STATUS_13_DLEN;
    }
    case VESC_COMMAND_HEARTBEAT_STATUS: {
        DECODE(VESC_Heartbeat_Status, VESC_convertRawToHeartbeatStatus);
        uint8_t header = v.data[VESC_HEARTBEAT_HEADER_BYTE];
        out[0] = header & VESC_HEARTBEAT_FLAGS_MASK;
        out[1] = GET(header, VESC_HEARTBEAT_RESET_REASON_MASK, VESC_HEARTBEAT_RESET_REASON_SHIFT);
        out[2] = v.data[VESC_HEARTBEAT_DEVICE_BYTE];
        return 3;
    }
    case VESC_COMMAND_MUX_CAMSEL: {
        DECODE(VESC_Mux_CamSel, VESC_convertRawToMuxCamSel);
        out[0] = v.cameraSelect;
        return 1;
    }
    case VESC_COMMAND_MUX_STATUS: {
        DECODE(VESC_Mux_Status, VESC_convertRawToMuxStatus);
        out[0] = v.settings.state; out[1] = v.settings.mode;
        out[2] = v.vtxConfig.power; out[3] = v.vtxConfig.band; out[4] = v.vtxConfig.channel;
        out[5] = v.cameraSelect; out[6] = v.vtxTemp; out[7] = v.boardTemp;
        return 8;
    }
    case VESC_COMMAND_STATUS_11: {
        DECODE(VESC_Status_11, VESC_convertRawToStatus11);
        out[0] = v.position; out[1] = v.speed; out[2] = v.current;
        out[3] = v.motorTemp; out[4] = v.errorCode;
        return 5;
    }
    case VESC_COMMAND_STATUS_12: {
        DECODE(VESC_Status_12, VESC_convertRawToStatus12);
        out[0] = v.w; out[1] = v.x; out[2] = v.y; out[3] = v.z;
        return 4;
    }
    default:
        return -1;
    }
}

/* Writes 8 bytes to `data` and returns the DLC, or -1. `in` must hold 10
 * doubles; the caller has already range-checked them, because out-of-range
 * float to integer casts inside libVescCan are undefined behaviour. */
int vcs_encode(uint8_t command, uint8_t id, const double *in, uint8_t *data)
{
    VESC_RawFrame raw;
    memset(&raw, 0, sizeof raw);

    switch (command) {
    case VESC_COMMAND_SET_DUTY:
    case VESC_COMMAND_SET_CURRENT:
    case VESC_COMMAND_SET_CURRENT_BRAKE:
    case VESC_COMMAND_SET_RPM:
    case VESC_COMMAND_SET_POS:
    case VESC_COMMAND_SET_CURRENT_REL:
    case VESC_COMMAND_SET_CURRENT_BRAKE_REL:
    case VESC_COMMAND_SET_CURRENT_HANDBRAKE:
    case VESC_COMMAND_SET_CURRENT_HANDBRAKE_REL:
        BEGIN(VESC_CommandFrame)
        v.command = command; v.commandData = F(0);
        END(VESC_convertCmdToRaw);
    case VESC_COMMAND_SET_ORIGIN:
        BEGIN(VESC_CommandFrame)
        v.command = command; v.commandDataExB = U8(0);
        END(VESC_convertCmdToRaw);
    case VESC_COMMAND_SET_POS_SPEED_LOOP:
        BEGIN(VESC_CommandFrame)
        v.command = command;
        v.commandDataEx_0 = F(0); v.commandDataEx_1 = F(1); v.commandDataEx_2 = F(2);
        END(VESC_convertCmdToRaw);
    case VESC_COMMAND_STATUS_1:
        BEGIN(VESC_Status_1)
        v.erpm = F(0); v.current = F(1); v.dutyCycle = F(2);
        END(VESC_convertStatus1ToRaw);
    case VESC_COMMAND_STATUS_2:
        BEGIN(VESC_Status_2)
        v.apmHours = F(0); v.apmHoursChg = F(1);
        END(VESC_convertStatus2ToRaw);
    case VESC_COMMAND_STATUS_3:
        BEGIN(VESC_Status_3)
        v.wattHours = F(0); v.wattHoursChg = F(1);
        END(VESC_convertStatus3ToRaw);
    case VESC_COMMAND_STATUS_4:
        BEGIN(VESC_Status_4)
        v.tempFet = F(0); v.tempMotor = F(1); v.currentIn = F(2); v.pidPos = F(3);
        END(VESC_convertStatus4ToRaw);
    case VESC_COMMAND_STATUS_5:
        BEGIN(VESC_Status_5)
        v.tachometer = F(0); v.voltsIn = F(1);
        END(VESC_convertStatus5ToRaw);
    case VESC_COMMAND_STATUS_6:
        BEGIN(VESC_Status_6)
        v.adc1 = F(0); v.adc2 = F(1); v.adc3 = F(2); v.ppm = F(3);
        END(VESC_convertStatus6ToRaw);
    case VESC_COMMAND_STATUS_7:
        BEGIN(VESC_Status_7)
        v.precisePos = F(0);
        END(VESC_convertStatus7ToRaw);
    case VESC_COMMAND_STATUS_8:
        BEGIN(VESC_Status_8)
        v.weightA = F(0); v.weightB = F(1); v.weightC = F(2); v.ph = F(3); v.distance = F(4);
        END(VESC_convertStatus8ToRaw);
    case VESC_COMMAND_STATUS_9:
        BEGIN(VESC_Status_9)
        v.voltage = F(0); v.current = F(1); v.temperature = F(2); v.charge = F(3);
        v.minutesToTarget = U8(4); v.batteryStatus = U8(5); v.safetyStatus = U8(6);
        END(VESC_convertStatus9ToRaw);
    case VESC_COMMAND_STATUS_10:
        BEGIN(VESC_Status_10)
        v.communicationState = (VESC_Status_10_CommunicationState)(int)in[0];
        v.controlMode = (VESC_Status_10_controlMode_t)in[1];
        END(VESC_convertStatus10ToRaw);
    case VESC_COMMAND_SET_CONFIG:
        BEGIN(VESC_SetConfig)
        if (id == HOTSWAP_ID) {
            v.data[VESC_HOTSWAP_CONFIG_FLAGS_BYTE] =
                PUT(0, HOTSWAP_CONTROL, 0) | PUT(1, HOTSWAP_RESETS, HOTSWAP_RESETS_SHIFT);
            v.data[VESC_HOTSWAP_CONFIG_EFUSE_BYTE] = U8(2);
        } else if (id == ANALOG_MUX_ID) {
            v.data[0] = PUT(0, VESC_MUX_SETTINGS_STATE_MASK, 0)
                | PUT(1, VESC_MUX_SETTINGS_MODE_MASK, VESC_MUX_SETTINGS_MODE_SHIFT);
            v.data[1] = PUT(2, VESC_MUX_VTX_POWER_MASK, 0)
                | PUT(3, VESC_MUX_VTX_BAND_MASK, VESC_MUX_VTX_BAND_SHIFT)
                | PUT(4, VESC_MUX_VTX_CHANNEL_MASK, VESC_MUX_VTX_CHANNEL_SHIFT);
        } else {
            v.data[0] = U8(0); v.data[1] = U8(1);
        }
        END(VESC_convertSetConfigToRaw);
    case VESC_COMMAND_STATUS_13:
        BEGIN(VESC_Status_13)
        if (id == HOTSWAP_ID) {
            v.data[VESC_HOTSWAP_STATUS_13_HS_BYTE] = U8(0);
            v.data[VESC_HOTSWAP_STATUS_13_EFUSE_BYTE] = U8(1);
            v.data[VESC_HOTSWAP_STATUS_13_RESISTOR_TEMP_BYTE] = U8(2);
            v.data[VESC_HOTSWAP_STATUS_13_LEFT_NUMBER_BYTE] = U8(3);
            v.data[VESC_HOTSWAP_STATUS_13_CENTER_NUMBER_BYTE] = U8(4);
            v.data[VESC_HOTSWAP_STATUS_13_RIGHT_NUMBER_BYTE] = U8(5);
            v.data[VESC_HOTSWAP_CONTROLLER_STATE_BYTE] |=
                PUT(6, VESC_HOTSWAP_CONTROLLER_STATE_MASK, VESC_HOTSWAP_CONTROLLER_STATE_SHIFT);
            v.data[VESC_HOTSWAP_LEFT_STATE_BYTE] |=
                PUT(7, VESC_HOTSWAP_LEFT_STATE_MASK, VESC_HOTSWAP_LEFT_STATE_SHIFT);
            v.data[VESC_HOTSWAP_CENTER_STATE_BYTE] |=
                PUT(8, VESC_HOTSWAP_CENTER_STATE_MASK, VESC_HOTSWAP_CENTER_STATE_SHIFT);
            v.data[VESC_HOTSWAP_RIGHT_STATE_BYTE] |=
                PUT(9, VESC_HOTSWAP_RIGHT_STATE_MASK, VESC_HOTSWAP_RIGHT_STATE_SHIFT);
        } else {
            for (int i = 0; i < VESC_CAN_STATUS_13_DLEN; i++) v.data[i] = U8(i);
        }
        END(VESC_convertStatus13ToRaw);
    case VESC_COMMAND_HEARTBEAT_STATUS:
        BEGIN(VESC_Heartbeat_Status)
        v.data[VESC_HEARTBEAT_HEADER_BYTE] = PUT(0, VESC_HEARTBEAT_FLAGS_MASK, 0)
            | PUT(1, VESC_HEARTBEAT_RESET_REASON_MASK, VESC_HEARTBEAT_RESET_REASON_SHIFT);
        v.data[VESC_HEARTBEAT_DEVICE_BYTE] = U8(2);
        END(VESC_convertHeartbeatStatusToRaw);
    case VESC_COMMAND_MUX_CAMSEL:
        BEGIN(VESC_Mux_CamSel)
        v.cameraSelect = U8(0);
        END(VESC_convertMuxCamSelToRaw);
    case VESC_COMMAND_MUX_STATUS:
        BEGIN(VESC_Mux_Status)
        v.settings.state = in[0] != 0;
        v.settings.mode = (VESC_Mux_Mode)(int)in[1];
        v.vtxConfig.power = (VESC_Mux_Power)(int)in[2];
        v.vtxConfig.band = (VESC_Mux_Band)(int)in[3];
        v.vtxConfig.channel = U8(4);
        v.cameraSelect = U8(5); v.vtxTemp = F(6); v.boardTemp = F(7);
        END(VESC_convertMuxStatusToRaw);
    case VESC_COMMAND_STATUS_11:
        BEGIN(VESC_Status_11)
        v.position = F(0); v.speed = F(1); v.current = F(2); v.motorTemp = F(3);
        v.errorCode = (VESC_Status_11_ErrorCode)(int)in[4];
        END(VESC_convertStatus11ToRaw);
    case VESC_COMMAND_STATUS_12:
        BEGIN(VESC_Status_12)
        v.w = F(0); v.x = F(1); v.y = F(2); v.z = F(3);
        END(VESC_convertStatus12ToRaw);
    default:
        return -1;
    }

    memcpy(data, raw.rawData, VESC_CAN_DLEN_MAX);
    return raw.can_dlc;
}
