#pragma once

#include <ntddk.h>
#include <wdf.h>
#include <vhf.h>

#include "ioctl.h"

#define MOUSE5_NT_DEVICE_NAME L"\\Device\\Mouse5VirtualTouchpad"
#define MOUSE5_DOS_DEVICE_NAME L"\\DosDevices\\Mouse5VirtualTouchpad"

typedef struct _DEVICE_CONTEXT {
    VHFHANDLE VhfHandle;
    BOOLEAN VhfReady;
    BOOLEAN TouchpadEnumerated;
    UCHAR InputMode;
    UCHAR SurfaceSwitch;
    UCHAR ButtonSwitch;
    ULONG LastErrorCode;
    ULONG SubmittedFrames;
    ULONG ResetFrames;
    ULONG FeatureGetCount;
    ULONG FeatureSetCount;
    ULONG LastFeatureReportId;
    ULONG LastInputScanTime;
    ULONG LastInputContactCount;
    ULONG LastInputTipMask;
    MOUSE5_CONTACT_FRAME LastFrame;
} DEVICE_CONTEXT, *PDEVICE_CONTEXT;

WDF_DECLARE_CONTEXT_TYPE_WITH_NAME(DEVICE_CONTEXT, Mouse5GetDeviceContext)

DRIVER_INITIALIZE DriverEntry;
EVT_WDF_DRIVER_DEVICE_ADD Mouse5EvtDeviceAdd;
EVT_WDF_IO_QUEUE_IO_DEVICE_CONTROL Mouse5EvtIoDeviceControl;
EVT_WDF_OBJECT_CONTEXT_CLEANUP Mouse5EvtDeviceContextCleanup;
EVT_VHF_ASYNC_OPERATION Mouse5EvtVhfAsyncOperationGetFeature;
EVT_VHF_ASYNC_OPERATION Mouse5EvtVhfAsyncOperationSetFeature;
