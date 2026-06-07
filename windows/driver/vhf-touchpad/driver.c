#include "driver.h"

#define MOUSE5_TOUCHPAD_REPORT_ID 0x01
#define MOUSE5_TOUCHPAD_CONFIDENCE_FLAG 0x02
#define MOUSE5_TOUCHPAD_TIP_FLAG 0x01

#pragma pack(push, 1)
typedef struct _MOUSE5_TOUCHPAD_CONTACT_REPORT {
    UCHAR Flags;
    UCHAR Id;
    USHORT X;
    USHORT Y;
} MOUSE5_TOUCHPAD_CONTACT_REPORT, *PMOUSE5_TOUCHPAD_CONTACT_REPORT;

typedef struct _MOUSE5_TOUCHPAD_INPUT_REPORT {
    MOUSE5_TOUCHPAD_CONTACT_REPORT Contacts[MOUSE5_MAX_CONTACTS];
    UCHAR ContactCount;
} MOUSE5_TOUCHPAD_INPUT_REPORT, *PMOUSE5_TOUCHPAD_INPUT_REPORT;
#pragma pack(pop)

static const UCHAR g_precisionTouchpadReportDescriptor[] = {
    0x05, 0x0d,       // Usage Page (Digitizers)
    0x09, 0x05,       // Usage (Touch Pad)
    0xa1, 0x01,       // Collection (Application)
    0x85, MOUSE5_TOUCHPAD_REPORT_ID,

    // Finger 0
    0x09, 0x22,       // Usage (Finger)
    0xa1, 0x02,       // Collection (Logical)
    0x09, 0x42,       // Usage (Tip Switch)
    0x09, 0x47,       // Usage (Confidence)
    0x15, 0x00,       // Logical Minimum (0)
    0x25, 0x01,       // Logical Maximum (1)
    0x75, 0x01,       // Report Size (1)
    0x95, 0x02,       // Report Count (2)
    0x81, 0x02,       // Input (Data,Var,Abs)
    0x95, 0x06,       // Report Count (6)
    0x81, 0x03,       // Input (Cnst,Var,Abs)
    0x09, 0x51,       // Usage (Contact Identifier)
    0x75, 0x08,
    0x95, 0x01,
    0x15, 0x00,
    0x25, 0x7f,
    0x81, 0x02,
    0x05, 0x01,       // Usage Page (Generic Desktop)
    0x09, 0x30,       // Usage (X)
    0x09, 0x31,       // Usage (Y)
    0x16, 0x00, 0x00,
    0x26, 0xff, 0x7f,
    0x75, 0x10,
    0x95, 0x02,
    0x81, 0x02,
    0xc0,             // End Collection

    // Finger 1
    0x05, 0x0d,
    0x09, 0x22,
    0xa1, 0x02,
    0x09, 0x42,
    0x09, 0x47,
    0x15, 0x00,
    0x25, 0x01,
    0x75, 0x01,
    0x95, 0x02,
    0x81, 0x02,
    0x95, 0x06,
    0x81, 0x03,
    0x09, 0x51,
    0x75, 0x08,
    0x95, 0x01,
    0x15, 0x00,
    0x25, 0x7f,
    0x81, 0x02,
    0x05, 0x01,
    0x09, 0x30,
    0x09, 0x31,
    0x16, 0x00, 0x00,
    0x26, 0xff, 0x7f,
    0x75, 0x10,
    0x95, 0x02,
    0x81, 0x02,
    0xc0,

    // Finger 2
    0x05, 0x0d,
    0x09, 0x22,
    0xa1, 0x02,
    0x09, 0x42,
    0x09, 0x47,
    0x15, 0x00,
    0x25, 0x01,
    0x75, 0x01,
    0x95, 0x02,
    0x81, 0x02,
    0x95, 0x06,
    0x81, 0x03,
    0x09, 0x51,
    0x75, 0x08,
    0x95, 0x01,
    0x15, 0x00,
    0x25, 0x7f,
    0x81, 0x02,
    0x05, 0x01,
    0x09, 0x30,
    0x09, 0x31,
    0x16, 0x00, 0x00,
    0x26, 0xff, 0x7f,
    0x75, 0x10,
    0x95, 0x02,
    0x81, 0x02,
    0xc0,

    // Finger 3
    0x05, 0x0d,
    0x09, 0x22,
    0xa1, 0x02,
    0x09, 0x42,
    0x09, 0x47,
    0x15, 0x00,
    0x25, 0x01,
    0x75, 0x01,
    0x95, 0x02,
    0x81, 0x02,
    0x95, 0x06,
    0x81, 0x03,
    0x09, 0x51,
    0x75, 0x08,
    0x95, 0x01,
    0x15, 0x00,
    0x25, 0x7f,
    0x81, 0x02,
    0x05, 0x01,
    0x09, 0x30,
    0x09, 0x31,
    0x16, 0x00, 0x00,
    0x26, 0xff, 0x7f,
    0x75, 0x10,
    0x95, 0x02,
    0x81, 0x02,
    0xc0,

    0x05, 0x0d,
    0x09, 0x54,       // Usage (Contact Count)
    0x75, 0x08,
    0x95, 0x01,
    0x15, 0x00,
    0x25, 0x04,
    0x81, 0x02,
    0xc0              // End Collection
};

static NTSTATUS Mouse5CreateVhf(_In_ WDFDEVICE Device);
static NTSTATUS Mouse5SubmitContactFrame(_Inout_ PDEVICE_CONTEXT Context, _In_ const MOUSE5_CONTACT_FRAME* Frame);
static NTSTATUS Mouse5SubmitHidReport(_Inout_ PDEVICE_CONTEXT Context, _In_ const MOUSE5_TOUCHPAD_INPUT_REPORT* Report);
static NTSTATUS Mouse5ResetContacts(_Inout_ PDEVICE_CONTEXT Context);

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
    context->LastErrorCode = STATUS_SUCCESS;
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
            statusBuffer->Version = 1;
            statusBuffer->VhfReady = context->VhfReady ? 1 : 0;
            statusBuffer->TouchpadEnumerated = context->TouchpadEnumerated ? 1 : 0;
            statusBuffer->LastError = context->LastErrorCode;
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

    MOUSE5_TOUCHPAD_INPUT_REPORT report;
    RtlZeroMemory(&report, sizeof(report));

    for (ULONG index = 0; index < Frame->Count; ++index) {
        const MOUSE5_CONTACT* source = &Frame->Contacts[index];
        MOUSE5_TOUCHPAD_CONTACT_REPORT* target = &report.Contacts[index];

        target->Flags = 0;
        if (source->Tip != 0) {
            target->Flags |= MOUSE5_TOUCHPAD_TIP_FLAG;
            report.ContactCount += 1;
        }
        if (source->Confidence != 0) {
            target->Flags |= MOUSE5_TOUCHPAD_CONFIDENCE_FLAG;
        }

        target->Id = source->Id;
        target->X = source->X;
        target->Y = source->Y;
    }

    RtlCopyMemory(&Context->LastFrame, Frame, sizeof(MOUSE5_CONTACT_FRAME));
    return Mouse5SubmitHidReport(Context, &report);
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
    return status;
}

static NTSTATUS Mouse5ResetContacts(_Inout_ PDEVICE_CONTEXT Context)
{
    MOUSE5_TOUCHPAD_INPUT_REPORT report;
    RtlZeroMemory(&report, sizeof(report));
    RtlZeroMemory(&Context->LastFrame, sizeof(MOUSE5_CONTACT_FRAME));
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
