#include "driver.h"

#define MOUSE5_TOUCHPAD_REPORT_ID 0x01
#define MOUSE5_MAX_COUNT_REPORT_ID 0x02
#define MOUSE5_PTPHQA_REPORT_ID 0x03
#define MOUSE5_INPUT_MODE_REPORT_ID 0x04
#define MOUSE5_FUNCTION_SWITCH_REPORT_ID 0x05
#define MOUSE5_MOUSE_REPORT_ID 0x06

#define MOUSE5_TOUCHPAD_CONFIDENCE_FLAG 0x01
#define MOUSE5_TOUCHPAD_TIP_FLAG 0x02
#define MOUSE5_TOUCHPAD_CONTACT_ID_SHIFT 2
#define MOUSE5_PAD_TYPE_NON_CLICKABLE 0x02
#define MOUSE5_INPUT_MODE_PRECISION_TOUCHPAD 0x03
#define MOUSE5_SCAN_TIME_UNITS_PER_FRAME 100

#pragma pack(push, 1)
typedef struct _MOUSE5_TOUCHPAD_CONTACT_REPORT {
    UCHAR FlagsAndId;
    USHORT X;
    USHORT Y;
} MOUSE5_TOUCHPAD_CONTACT_REPORT, *PMOUSE5_TOUCHPAD_CONTACT_REPORT;

typedef struct _MOUSE5_TOUCHPAD_INPUT_REPORT {
    UCHAR ReportId;
    MOUSE5_TOUCHPAD_CONTACT_REPORT Contact;
    USHORT ScanTime;
    UCHAR ContactCount;
    UCHAR Buttons;
} MOUSE5_TOUCHPAD_INPUT_REPORT, *PMOUSE5_TOUCHPAD_INPUT_REPORT;
#pragma pack(pop)

static const UCHAR g_ptpHqaBlob[256] = {
    0xfc, 0x28, 0xfe, 0x84, 0x40, 0xcb, 0x9a, 0x87,
    0x0d, 0xbe, 0x57, 0x3c, 0xb6, 0x70, 0x09, 0x88, 0x07,
    0x97, 0x2d, 0x2b, 0xe3, 0x38, 0x34, 0xb6, 0x6c, 0xed, 0xb0, 0xf7, 0xe5, 0x9c, 0xf6, 0xc2, 0x2e, 0x84,
    0x1b, 0xe8, 0xb4, 0x51, 0x78, 0x43, 0x1f, 0x28, 0x4b, 0x7c, 0x2d, 0x53, 0xaf, 0xfc, 0x47, 0x70, 0x1b,
    0x59, 0x6f, 0x74, 0x43, 0xc4, 0xf3, 0x47, 0x18, 0x53, 0x1a, 0xa2, 0xa1, 0x71, 0xc7, 0x95, 0x0e, 0x31,
    0x55, 0x21, 0xd3, 0xb5, 0x1e, 0xe9, 0x0c, 0xba, 0xec, 0xb8, 0x89, 0x19, 0x3e, 0xb3, 0xaf, 0x75, 0x81,
    0x9d, 0x53, 0xb9, 0x41, 0x57, 0xf4, 0x6d, 0x39, 0x25, 0x29, 0x7c, 0x87, 0xd9, 0xb4, 0x98, 0x45, 0x7d,
    0xa7, 0x26, 0x9c, 0x65, 0x3b, 0x85, 0x68, 0x89, 0xd7, 0x3b, 0xbd, 0xff, 0x14, 0x67, 0xf2, 0x2b, 0xf0,
    0x2a, 0x41, 0x54, 0xf0, 0xfd, 0x2c, 0x66, 0x7c, 0xf8, 0xc0, 0x8f, 0x33, 0x13, 0x03, 0xf1, 0xd3, 0xc1, 0x0b,
    0x89, 0xd9, 0x1b, 0x62, 0xcd, 0x51, 0xb7, 0x80, 0xb8, 0xaf, 0x3a, 0x10, 0xc1, 0x8a, 0x5b, 0xe8, 0x8a,
    0x56, 0xf0, 0x8c, 0xaa, 0xfa, 0x35, 0xe9, 0x42, 0xc4, 0xd8, 0x55, 0xc3, 0x38, 0xcc, 0x2b, 0x53, 0x5c,
    0x69, 0x52, 0xd5, 0xc8, 0x73, 0x02, 0x38, 0x7c, 0x73, 0xb6, 0x41, 0xe7, 0xff, 0x05, 0xd8, 0x2b, 0x79,
    0x9a, 0xe2, 0x34, 0x60, 0x8f, 0xa3, 0x32, 0x1f, 0x09, 0x78, 0x62, 0xbc, 0x80, 0xe3, 0x0f, 0xbd, 0x65,
    0x20, 0x08, 0x13, 0xc1, 0xe2, 0xee, 0x53, 0x2d, 0x86, 0x7e, 0xa7, 0x5a, 0xc5, 0xd3, 0x7d, 0x98, 0xbe,
    0x31, 0x48, 0x1f, 0xfb, 0xda, 0xaf, 0xa2, 0xa8, 0x6a, 0x89, 0xd6, 0xbf, 0xf2, 0xd3, 0x32, 0x2a, 0x9a,
    0xe4, 0xcf, 0x17, 0xb7, 0xb8, 0xf4, 0xe1, 0x33, 0x08, 0x24, 0x8b, 0xc4, 0x43, 0xa5, 0xe5, 0x24, 0xc2,
};

static const UCHAR g_precisionTouchpadReportDescriptor[] = {
    0x05, 0x0d,       // Usage Page (Digitizers)
    0x09, 0x05,       // Usage (Touch Pad)
    0xa1, 0x01,       // Collection (Application)
    0x85, MOUSE5_TOUCHPAD_REPORT_ID,

    // Finger 0
    0x09, 0x22,       // Usage (Finger)
    0xa1, 0x02,       // Collection (Logical)
    0x15, 0x00,       // Logical Minimum (0)
    0x25, 0x01,       // Logical Maximum (1)
    0x09, 0x47,       // Usage (Confidence)
    0x09, 0x42,       // Usage (Tip Switch)
    0x75, 0x01,       // Report Size (1)
    0x95, 0x02,       // Report Count (2)
    0x81, 0x02,       // Input (Data,Var,Abs)
    0x95, 0x01,       // Report Count (1)
    0x75, 0x02,       // Report Size (2)
    0x25, 0x03,       // Logical Maximum (3)
    0x09, 0x51,       // Usage (Contact Identifier)
    0x81, 0x02,       // Input (Data,Var,Abs)
    0x75, 0x01,       // Report Size (1)
    0x95, 0x04,       // Report Count (4)
    0x81, 0x03,       // Input (Cnst,Var,Abs)
    0x05, 0x01,       // Usage Page (Generic Desktop)
    0x15, 0x00,       // Logical Minimum (0)
    0x26, 0xff, 0x7f, // Logical Maximum (32767)
    0x75, 0x10,       // Report Size (16)
    0x55, 0x0e,       // Unit Exponent (-2)
    0x65, 0x13,       // Unit (Inch, EngLinear)
    0x09, 0x30,       // Usage (X)
    0x35, 0x00,       // Physical Minimum (0)
    0x46, 0x90, 0x01, // Physical Maximum (400)
    0x95, 0x01,       // Report Count (1)
    0x81, 0x02,       // Input (Data,Var,Abs)
    0x46, 0x13, 0x01, // Physical Maximum (275)
    0x09, 0x31,       // Usage (Y)
    0x81, 0x02,       // Input (Data,Var,Abs)
    0xc0,             // End Collection

    0x55, 0x0c,                         // Unit Exponent (-4)
    0x66, 0x01, 0x10,                   // Unit (Seconds)
    0x47, 0xff, 0xff, 0x00, 0x00,       // Physical Maximum (65535)
    0x27, 0xff, 0xff, 0x00, 0x00,       // Logical Maximum (65535)
    0x75, 0x10,                         // Report Size (16)
    0x95, 0x01,                         // Report Count (1)
    0x05, 0x0d,                         // Usage Page (Digitizers)
    0x09, 0x56,                         // Usage (Scan Time)
    0x81, 0x02,                         // Input (Data,Var,Abs)
    0x09, 0x54,       // Usage (Contact Count)
    0x75, 0x08,
    0x95, 0x01,
    0x15, 0x00,
    0x25, 0x7f,
    0x81, 0x02,
    0x05, 0x09,                         // Usage Page (Button)
    0x09, 0x01,                         // Usage (Button 1)
    0x09, 0x02,                         // Usage (Button 2)
    0x09, 0x03,                         // Usage (Button 3)
    0x25, 0x01,                         // Logical Maximum (1)
    0x75, 0x01,                         // Report Size (1)
    0x95, 0x03,                         // Report Count (3)
    0x81, 0x02,                         // Input (Data,Var,Abs)
    0x95, 0x05,                         // Report Count (5)
    0x81, 0x03,                         // Input (Cnst,Var,Abs)
    0x05, 0x0d,                         // Usage Page (Digitizers)
    0x85, MOUSE5_MAX_COUNT_REPORT_ID,   // Report ID (Feature)
    0x09, 0x55,                         // Usage (Contact Count Maximum)
    0x09, 0x59,                         // Usage (Pad Type)
    0x75, 0x04,                         // Report Size (4)
    0x95, 0x02,                         // Report Count (2)
    0x25, 0x0f,                         // Logical Maximum (15)
    0xb1, 0x02,                         // Feature (Data,Var,Abs)
    0x06, 0x00, 0xff,                   // Usage Page (Vendor Defined)
    0x85, MOUSE5_PTPHQA_REPORT_ID,      // Report ID (PTPHQA)
    0x09, 0xc5,                         // Usage (Device Certification Status)
    0x15, 0x00,                         // Logical Minimum (0)
    0x26, 0xff, 0x00,                   // Logical Maximum (255)
    0x75, 0x08,                         // Report Size (8)
    0x96, 0x00, 0x01,                   // Report Count (256)
    0xb1, 0x02,                         // Feature (Data,Var,Abs)
    0xc0,                               // End Collection

    // Configuration TLC
    0x05, 0x0d,                         // Usage Page (Digitizers)
    0x09, 0x0e,                         // Usage (Configuration)
    0xa1, 0x01,                         // Collection (Application)
    0x85, MOUSE5_INPUT_MODE_REPORT_ID,  // Report ID (Feature)
    0x09, 0x22,                         // Usage (Finger)
    0xa1, 0x02,                         // Collection (Logical)
    0x09, 0x52,                         // Usage (Input Mode)
    0x15, 0x00,                         // Logical Minimum (0)
    0x25, 0x0a,                         // Logical Maximum (10)
    0x75, 0x08,                         // Report Size (8)
    0x95, 0x01,                         // Report Count (1)
    0xb1, 0x02,                         // Feature (Data,Var,Abs)
    0xc0,                               // End Collection
    0x09, 0x22,                         // Usage (Finger)
    0xa1, 0x00,                         // Collection (Physical)
    0x85, MOUSE5_FUNCTION_SWITCH_REPORT_ID,
    0x09, 0x57,                         // Usage (Surface Switch)
    0x09, 0x58,                         // Usage (Button Switch)
    0x75, 0x01,                         // Report Size (1)
    0x95, 0x02,                         // Report Count (2)
    0x25, 0x01,                         // Logical Maximum (1)
    0xb1, 0x02,                         // Feature (Data,Var,Abs)
    0x95, 0x06,                         // Report Count (6)
    0xb1, 0x03,                         // Feature (Cnst,Var,Abs)
    0xc0,                               // End Collection
    0xc0,                               // End Collection

    // Mouse TLC required by the Windows Precision Touchpad sample.
    0x05, 0x01,                         // Usage Page (Generic Desktop)
    0x09, 0x02,                         // Usage (Mouse)
    0xa1, 0x01,                         // Collection (Application)
    0x85, MOUSE5_MOUSE_REPORT_ID,       // Report ID (Mouse)
    0x09, 0x01,                         // Usage (Pointer)
    0xa1, 0x00,                         // Collection (Physical)
    0x05, 0x09,                         // Usage Page (Button)
    0x19, 0x01,                         // Usage Minimum (Button 1)
    0x29, 0x02,                         // Usage Maximum (Button 2)
    0x25, 0x01,                         // Logical Maximum (1)
    0x75, 0x01,                         // Report Size (1)
    0x95, 0x02,                         // Report Count (2)
    0x81, 0x02,                         // Input (Data,Var,Abs)
    0x95, 0x06,                         // Report Count (6)
    0x81, 0x03,                         // Input (Cnst,Var,Abs)
    0x05, 0x01,                         // Usage Page (Generic Desktop)
    0x09, 0x30,                         // Usage (X)
    0x09, 0x31,                         // Usage (Y)
    0x75, 0x10,                         // Report Size (16)
    0x95, 0x02,                         // Report Count (2)
    0x25, 0x0a,                         // Logical Maximum (10)
    0x81, 0x06,                         // Input (Data,Var,Rel)
    0xc0,                               // End Collection
    0xc0                                // End Collection
};

static NTSTATUS Mouse5CreateVhf(_In_ WDFDEVICE Device);
static NTSTATUS Mouse5SubmitContactFrame(_Inout_ PDEVICE_CONTEXT Context, _In_ const MOUSE5_CONTACT_FRAME* Frame);
static NTSTATUS Mouse5SubmitHidReport(_Inout_ PDEVICE_CONTEXT Context, _In_ const MOUSE5_TOUCHPAD_INPUT_REPORT* Report);
static NTSTATUS Mouse5ResetContacts(_Inout_ PDEVICE_CONTEXT Context);
static NTSTATUS Mouse5GetFeatureBuffer(_In_ PHID_XFER_PACKET Packet, _In_ UCHAR ReportId, _In_ ULONG DataLength, _Outptr_result_bytebuffer_(DataLength) PUCHAR* Data);
static NTSTATUS Mouse5ReadFeatureBuffer(_In_ PHID_XFER_PACKET Packet, _In_ UCHAR ReportId, _In_ ULONG DataLength, _Outptr_result_bytebuffer_(DataLength) PUCHAR* Data);
static UCHAR Mouse5FunctionSwitchByte(_In_ PDEVICE_CONTEXT Context);
static UCHAR Mouse5PacketReportId(_In_ PHID_XFER_PACKET Packet);

NTSTATUS DriverEntry(_In_ PDRIVER_OBJECT DriverObject, _In_ PUNICODE_STRING RegistryPath)
{
    WDF_DRIVER_CONFIG config;
    WDF_DRIVER_CONFIG_INIT(&config, Mouse5EvtDeviceAdd);
    return WdfDriverCreate(DriverObject, RegistryPath, WDF_NO_OBJECT_ATTRIBUTES, &config, WDF_NO_HANDLE);
}

NTSTATUS Mouse5EvtDeviceAdd(_In_ WDFDRIVER Driver, _Inout_ PWDFDEVICE_INIT DeviceInit)
{
    UNREFERENCED_PARAMETER(Driver);

    NTSTATUS status;
    WDFDEVICE device;
    WDF_OBJECT_ATTRIBUTES attributes;
    WDF_IO_QUEUE_CONFIG queueConfig;
    UNICODE_STRING ntName;
    UNICODE_STRING dosName;
    DECLARE_CONST_UNICODE_STRING(
        deviceSddl,
        L"D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;WD)");

    RtlInitUnicodeString(&ntName, MOUSE5_NT_DEVICE_NAME);
    status = WdfDeviceInitAssignName(DeviceInit, &ntName);
    if (!NT_SUCCESS(status)) {
        return status;
    }

    status = WdfDeviceInitAssignSDDLString(DeviceInit, &deviceSddl);
    if (!NT_SUCCESS(status)) {
        return status;
    }

    WDF_OBJECT_ATTRIBUTES_INIT_CONTEXT_TYPE(&attributes, DEVICE_CONTEXT);
    attributes.EvtCleanupCallback = Mouse5EvtDeviceContextCleanup;

    status = WdfDeviceCreate(&DeviceInit, &attributes, &device);
    if (!NT_SUCCESS(status)) {
        return status;
    }

    RtlInitUnicodeString(&dosName, MOUSE5_DOS_DEVICE_NAME);
    status = WdfDeviceCreateSymbolicLink(device, &dosName);
    if (!NT_SUCCESS(status)) {
        return status;
    }

    WDF_IO_QUEUE_CONFIG_INIT_DEFAULT_QUEUE(&queueConfig, WdfIoQueueDispatchSequential);
    queueConfig.EvtIoDeviceControl = Mouse5EvtIoDeviceControl;
    status = WdfIoQueueCreate(device, &queueConfig, WDF_NO_OBJECT_ATTRIBUTES, WDF_NO_HANDLE);
    if (!NT_SUCCESS(status)) {
        return status;
    }

    PDEVICE_CONTEXT context = Mouse5GetDeviceContext(device);
    context->VhfHandle = NULL;
    context->VhfReady = FALSE;
    context->TouchpadEnumerated = FALSE;
    context->InputMode = MOUSE5_INPUT_MODE_PRECISION_TOUCHPAD;
    context->SurfaceSwitch = 1;
    context->ButtonSwitch = 1;
    context->LastErrorCode = STATUS_SUCCESS;
    context->SubmittedFrames = 0;
    context->ResetFrames = 0;
    context->FeatureGetCount = 0;
    context->FeatureSetCount = 0;
    context->LastFeatureReportId = 0;
    context->LastInputScanTime = 0;
    context->LastInputContactCount = 0;
    context->LastInputTipMask = 0;
    RtlZeroMemory(&context->LastFrame, sizeof(context->LastFrame));

    return Mouse5CreateVhf(device);
}

VOID Mouse5EvtIoDeviceControl(
    _In_ WDFQUEUE Queue,
    _In_ WDFREQUEST Request,
    _In_ size_t OutputBufferLength,
    _In_ size_t InputBufferLength,
    _In_ ULONG IoControlCode)
{
    UNREFERENCED_PARAMETER(OutputBufferLength);
    UNREFERENCED_PARAMETER(InputBufferLength);

    WDFDEVICE device = WdfIoQueueGetDevice(Queue);
    PDEVICE_CONTEXT context = Mouse5GetDeviceContext(device);
    NTSTATUS status = STATUS_SUCCESS;
    size_t bytes = 0;

    switch (IoControlCode) {
    case IOCTL_MOUSE5_GET_STATUS: {
        PMOUSE5_DRIVER_STATUS statusBuffer = NULL;
        status = WdfRequestRetrieveOutputBuffer(Request, sizeof(MOUSE5_DRIVER_STATUS), (PVOID*)&statusBuffer, NULL);
        if (NT_SUCCESS(status)) {
            statusBuffer->Version = 3;
            statusBuffer->VhfReady = context->VhfReady ? 1 : 0;
            statusBuffer->TouchpadEnumerated = context->TouchpadEnumerated ? 1 : 0;
            statusBuffer->LastError = context->LastErrorCode;
            statusBuffer->InputMode = context->InputMode;
            statusBuffer->SurfaceSwitch = context->SurfaceSwitch;
            statusBuffer->ButtonSwitch = context->ButtonSwitch;
            statusBuffer->SubmittedFrames = context->SubmittedFrames;
            statusBuffer->ResetFrames = context->ResetFrames;
            statusBuffer->FeatureGetCount = context->FeatureGetCount;
            statusBuffer->FeatureSetCount = context->FeatureSetCount;
            statusBuffer->LastFeatureReportId = context->LastFeatureReportId;
            statusBuffer->LastInputScanTime = context->LastInputScanTime;
            statusBuffer->LastInputContactCount = context->LastInputContactCount;
            statusBuffer->LastInputTipMask = context->LastInputTipMask;
            bytes = sizeof(MOUSE5_DRIVER_STATUS);
        }
        break;
    }
    case IOCTL_MOUSE5_SUBMIT_FRAME: {
        PMOUSE5_CONTACT_FRAME frame = NULL;
        status = WdfRequestRetrieveInputBuffer(Request, sizeof(MOUSE5_CONTACT_FRAME), (PVOID*)&frame, NULL);
        if (NT_SUCCESS(status)) {
            status = Mouse5SubmitContactFrame(context, frame);
        }
        break;
    }
    case IOCTL_MOUSE5_RESET_CONTACTS:
        status = Mouse5ResetContacts(context);
        break;
    default:
        status = STATUS_INVALID_DEVICE_REQUEST;
        break;
    }

    WdfRequestCompleteWithInformation(Request, status, bytes);
}

static NTSTATUS Mouse5CreateVhf(_In_ WDFDEVICE Device)
{
    PDEVICE_CONTEXT context = Mouse5GetDeviceContext(Device);
    VHF_CONFIG vhfConfig;

    VHF_CONFIG_INIT(
        &vhfConfig,
        WdfDeviceWdmGetDeviceObject(Device),
        sizeof(g_precisionTouchpadReportDescriptor),
        (PUCHAR)g_precisionTouchpadReportDescriptor);
    vhfConfig.VhfClientContext = context;
    vhfConfig.VendorID = 0x1209;
    vhfConfig.ProductID = 0x5A05;
    vhfConfig.VersionNumber = 1;
    vhfConfig.EvtVhfAsyncOperationGetFeature = Mouse5EvtVhfAsyncOperationGetFeature;
    vhfConfig.EvtVhfAsyncOperationSetFeature = Mouse5EvtVhfAsyncOperationSetFeature;

    NTSTATUS status = VhfCreate(&vhfConfig, &context->VhfHandle);
    if (!NT_SUCCESS(status)) {
        context->LastErrorCode = status;
        return status;
    }

    status = VhfStart(context->VhfHandle);
    if (!NT_SUCCESS(status)) {
        context->LastErrorCode = status;
        return status;
    }

    context->VhfReady = TRUE;
    context->TouchpadEnumerated = TRUE;
    context->LastErrorCode = STATUS_SUCCESS;
    return STATUS_SUCCESS;
}

static NTSTATUS Mouse5SubmitContactFrame(_Inout_ PDEVICE_CONTEXT Context, _In_ const MOUSE5_CONTACT_FRAME* Frame)
{
    if (Frame->Count > MOUSE5_MAX_CONTACTS) {
        Context->LastErrorCode = (ULONG)STATUS_INVALID_PARAMETER;
        return STATUS_INVALID_PARAMETER;
    }

    ULONG tipMask = 0;
    USHORT scanTime = Frame->Count == 0
        ? 0
        : (USHORT)(Frame->Contacts[0].Timestamp * MOUSE5_SCAN_TIME_UNITS_PER_FRAME);

    for (ULONG index = 0; index < Frame->Count; ++index) {
        const MOUSE5_CONTACT* source = &Frame->Contacts[index];
        if (source->Tip != 0) {
            tipMask |= (1UL << index);
        }
    }

    Context->LastInputScanTime = scanTime;
    Context->LastInputContactCount = Frame->Count;
    Context->LastInputTipMask = tipMask;
    RtlCopyMemory(&Context->LastFrame, Frame, sizeof(MOUSE5_CONTACT_FRAME));

    if (Frame->Count == 0) {
        MOUSE5_TOUCHPAD_INPUT_REPORT report;
        RtlZeroMemory(&report, sizeof(report));
        report.ReportId = MOUSE5_TOUCHPAD_REPORT_ID;
        return Mouse5SubmitHidReport(Context, &report);
    }

    for (ULONG index = 0; index < Frame->Count; ++index) {
        const MOUSE5_CONTACT* source = &Frame->Contacts[index];
        MOUSE5_TOUCHPAD_INPUT_REPORT report;
        RtlZeroMemory(&report, sizeof(report));
        report.ReportId = MOUSE5_TOUCHPAD_REPORT_ID;

        report.Contact.FlagsAndId = (source->Id & 0x03) << MOUSE5_TOUCHPAD_CONTACT_ID_SHIFT;
        if (source->Confidence != 0) {
            report.Contact.FlagsAndId |= MOUSE5_TOUCHPAD_CONFIDENCE_FLAG;
        }
        if (source->Tip != 0) {
            report.Contact.FlagsAndId |= MOUSE5_TOUCHPAD_TIP_FLAG;
        }

        report.Contact.X = source->X;
        report.Contact.Y = source->Y;
        report.ScanTime = scanTime;
        report.ContactCount = index == 0 ? (UCHAR)Frame->Count : 0;

        NTSTATUS status = Mouse5SubmitHidReport(Context, &report);
        if (!NT_SUCCESS(status)) {
            return status;
        }
    }

    return STATUS_SUCCESS;
}

static NTSTATUS Mouse5SubmitHidReport(_Inout_ PDEVICE_CONTEXT Context, _In_ const MOUSE5_TOUCHPAD_INPUT_REPORT* Report)
{
    if (Context->VhfHandle == NULL || !Context->VhfReady) {
        Context->LastErrorCode = (ULONG)STATUS_DEVICE_NOT_READY;
        return STATUS_DEVICE_NOT_READY;
    }

    HID_XFER_PACKET packet;
    RtlZeroMemory(&packet, sizeof(packet));
    packet.reportBuffer = (PUCHAR)Report;
    packet.reportBufferLen = sizeof(*Report);
    packet.reportId = MOUSE5_TOUCHPAD_REPORT_ID;

    NTSTATUS status = VhfReadReportSubmit(Context->VhfHandle, &packet);
    Context->LastErrorCode = (ULONG)status;
    if (NT_SUCCESS(status)) {
        Context->SubmittedFrames += 1;
    }
    return status;
}

static NTSTATUS Mouse5ResetContacts(_Inout_ PDEVICE_CONTEXT Context)
{
    MOUSE5_TOUCHPAD_INPUT_REPORT report;
    RtlZeroMemory(&report, sizeof(report));
    report.ReportId = MOUSE5_TOUCHPAD_REPORT_ID;
    RtlZeroMemory(&Context->LastFrame, sizeof(MOUSE5_CONTACT_FRAME));
    Context->LastInputScanTime = 0;
    Context->LastInputContactCount = 0;
    Context->LastInputTipMask = 0;
    Context->ResetFrames += 1;
    return Mouse5SubmitHidReport(Context, &report);
}

VOID Mouse5EvtDeviceContextCleanup(_In_ WDFOBJECT DeviceObject)
{
    WDFDEVICE device = (WDFDEVICE)DeviceObject;
    PDEVICE_CONTEXT context = Mouse5GetDeviceContext(device);
    if (context->VhfHandle != NULL) {
        VhfDelete(context->VhfHandle, TRUE);
        context->VhfHandle = NULL;
    }
}

VOID Mouse5EvtVhfAsyncOperationGetFeature(
    _In_ PVOID VhfClientContext,
    _In_ VHFOPERATIONHANDLE VhfOperationHandle,
    _In_opt_ PVOID VhfOperationContext,
    _In_ PHID_XFER_PACKET HidTransferPacket)
{
    UNREFERENCED_PARAMETER(VhfOperationContext);

    PDEVICE_CONTEXT context = (PDEVICE_CONTEXT)VhfClientContext;
    NTSTATUS status = STATUS_SUCCESS;
    PUCHAR data = NULL;
    UCHAR reportId = Mouse5PacketReportId(HidTransferPacket);
    context->FeatureGetCount += 1;
    context->LastFeatureReportId = reportId;

    switch (reportId) {
    case MOUSE5_MAX_COUNT_REPORT_ID: {
        status = Mouse5GetFeatureBuffer(HidTransferPacket, MOUSE5_MAX_COUNT_REPORT_ID, 1, &data);
        if (NT_SUCCESS(status)) {
            data[0] = (UCHAR)((MOUSE5_MAX_CONTACTS & 0x0f) | (MOUSE5_PAD_TYPE_NON_CLICKABLE << 4));
        }
        break;
    }
    case MOUSE5_PTPHQA_REPORT_ID:
        status = Mouse5GetFeatureBuffer(HidTransferPacket, MOUSE5_PTPHQA_REPORT_ID, sizeof(g_ptpHqaBlob), &data);
        if (NT_SUCCESS(status)) {
            RtlCopyMemory(data, g_ptpHqaBlob, sizeof(g_ptpHqaBlob));
        }
        break;
    case MOUSE5_INPUT_MODE_REPORT_ID:
        status = Mouse5GetFeatureBuffer(HidTransferPacket, MOUSE5_INPUT_MODE_REPORT_ID, 1, &data);
        if (NT_SUCCESS(status)) {
            data[0] = context->InputMode;
        }
        break;
    case MOUSE5_FUNCTION_SWITCH_REPORT_ID:
        status = Mouse5GetFeatureBuffer(HidTransferPacket, MOUSE5_FUNCTION_SWITCH_REPORT_ID, 1, &data);
        if (NT_SUCCESS(status)) {
            data[0] = Mouse5FunctionSwitchByte(context);
        }
        break;
    default:
        status = STATUS_NOT_SUPPORTED;
        break;
    }

    context->LastErrorCode = (ULONG)status;
    VhfAsyncOperationComplete(VhfOperationHandle, status);
}

VOID Mouse5EvtVhfAsyncOperationSetFeature(
    _In_ PVOID VhfClientContext,
    _In_ VHFOPERATIONHANDLE VhfOperationHandle,
    _In_opt_ PVOID VhfOperationContext,
    _In_ PHID_XFER_PACKET HidTransferPacket)
{
    UNREFERENCED_PARAMETER(VhfOperationContext);

    PDEVICE_CONTEXT context = (PDEVICE_CONTEXT)VhfClientContext;
    NTSTATUS status = STATUS_SUCCESS;
    PUCHAR data = NULL;
    UCHAR reportId = Mouse5PacketReportId(HidTransferPacket);
    context->FeatureSetCount += 1;
    context->LastFeatureReportId = reportId;

    switch (reportId) {
    case MOUSE5_INPUT_MODE_REPORT_ID:
        status = Mouse5ReadFeatureBuffer(HidTransferPacket, MOUSE5_INPUT_MODE_REPORT_ID, 1, &data);
        if (NT_SUCCESS(status)) {
            context->InputMode = data[0];
        }
        break;
    case MOUSE5_FUNCTION_SWITCH_REPORT_ID:
        status = Mouse5ReadFeatureBuffer(HidTransferPacket, MOUSE5_FUNCTION_SWITCH_REPORT_ID, 1, &data);
        if (NT_SUCCESS(status)) {
            context->SurfaceSwitch = (data[0] & 0x01) ? 1 : 0;
            context->ButtonSwitch = (data[0] & 0x02) ? 1 : 0;
        }
        break;
    default:
        status = STATUS_NOT_SUPPORTED;
        break;
    }

    context->LastErrorCode = (ULONG)status;
    VhfAsyncOperationComplete(VhfOperationHandle, status);
}

static NTSTATUS Mouse5GetFeatureBuffer(_In_ PHID_XFER_PACKET Packet, _In_ UCHAR ReportId, _In_ ULONG DataLength, _Outptr_result_bytebuffer_(DataLength) PUCHAR* Data)
{
    *Data = NULL;
    if (Packet == NULL || Packet->reportBuffer == NULL) {
        return STATUS_INVALID_PARAMETER;
    }

    if (Packet->reportBufferLen >= DataLength + 1) {
        Packet->reportBuffer[0] = ReportId;
        *Data = Packet->reportBuffer + 1;
        return STATUS_SUCCESS;
    }

    return STATUS_BUFFER_TOO_SMALL;
}

static NTSTATUS Mouse5ReadFeatureBuffer(_In_ PHID_XFER_PACKET Packet, _In_ UCHAR ReportId, _In_ ULONG DataLength, _Outptr_result_bytebuffer_(DataLength) PUCHAR* Data)
{
    *Data = NULL;
    if (Packet == NULL || Packet->reportBuffer == NULL) {
        return STATUS_INVALID_PARAMETER;
    }

    if (Packet->reportBufferLen >= DataLength + 1 && Packet->reportBuffer[0] == ReportId) {
        *Data = Packet->reportBuffer + 1;
        return STATUS_SUCCESS;
    }

    if (Packet->reportId == ReportId && Packet->reportBufferLen >= DataLength) {
        *Data = Packet->reportBuffer;
        return STATUS_SUCCESS;
    }

    return STATUS_BUFFER_TOO_SMALL;
}

static UCHAR Mouse5FunctionSwitchByte(_In_ PDEVICE_CONTEXT Context)
{
    return (UCHAR)((Context->SurfaceSwitch ? 0x01 : 0x00) | (Context->ButtonSwitch ? 0x02 : 0x00));
}

static UCHAR Mouse5PacketReportId(_In_ PHID_XFER_PACKET Packet)
{
    if (Packet == NULL) {
        return 0;
    }

    if (Packet->reportId != 0) {
        return Packet->reportId;
    }

    if (Packet->reportBuffer != NULL && Packet->reportBufferLen > 0) {
        return Packet->reportBuffer[0];
    }

    return 0;
}
