//! Narrow Windows spooler boundary for printer enumeration and raw ESC/POS jobs.
//! All unsafe pointer handling is isolated in this crate.

#![allow(unsafe_code)]

use std::mem::size_of;
use std::ptr;

use windows::Win32::Graphics::Printing::{
    ClosePrinter, DOC_INFO_1W, EndDocPrinter, EndPagePrinter, EnumPrintersW, OpenPrinterW,
    PRINTER_ENUM_CONNECTIONS, PRINTER_ENUM_LOCAL, PRINTER_HANDLE, PRINTER_INFO_4W,
    StartDocPrinterW, StartPagePrinter, WritePrinter,
};
use windows::core::{PCWSTR, PWSTR};

#[derive(Debug, Clone)]
pub struct Printer {
    pub name: String,
    pub is_default: bool,
}

fn wide_to_string(pointer: PWSTR) -> Option<String> {
    if pointer.is_null() {
        return None;
    }
    // The Windows spooler owns this null-terminated string inside the buffer
    // returned by EnumPrintersW. It remains valid while that buffer is alive.
    let mut length = 0usize;
    unsafe {
        while *pointer.0.add(length) != 0 {
            length += 1;
        }
        Some(String::from_utf16_lossy(std::slice::from_raw_parts(
            pointer.0, length,
        )))
    }
}

pub fn list_printers() -> Result<Vec<Printer>, String> {
    let mut needed = 0u32;
    let mut returned = 0u32;
    // First call obtains the required buffer size; ERROR_INSUFFICIENT_BUFFER
    // is expected when printers are present.
    unsafe {
        let _ = EnumPrintersW(
            PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS,
            PCWSTR::null(),
            4,
            None,
            &mut needed,
            &mut returned,
        );
    }
    if needed == 0 {
        return Ok(Vec::new());
    }
    let mut buffer = vec![0u8; needed as usize];
    unsafe {
        EnumPrintersW(
            PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS,
            PCWSTR::null(),
            4,
            Some(&mut buffer),
            &mut needed,
            &mut returned,
        )
        .map_err(|e| format!("Could not list Windows printers: {e}"))?;
    }

    let default = default_printer_name();
    let item_size = size_of::<PRINTER_INFO_4W>();
    let mut printers = Vec::with_capacity(returned as usize);
    for index in 0..returned as usize {
        let offset = index
            .checked_mul(item_size)
            .ok_or_else(|| "Windows returned an invalid printer list".to_owned())?;
        if offset + item_size > buffer.len() {
            return Err("Windows returned a truncated printer list".into());
        }
        // EnumPrintersW supplies pointers into `buffer`; read each potentially
        // unaligned record from that buffer, then copy the pointed-to name.
        let info =
            unsafe { ptr::read_unaligned(buffer.as_ptr().add(offset).cast::<PRINTER_INFO_4W>()) };
        if let Some(name) = wide_to_string(info.pPrinterName) {
            printers.push(Printer {
                is_default: default.as_deref() == Some(name.as_str()),
                name,
            });
        }
    }
    printers.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(printers)
}

fn default_printer_name() -> Option<String> {
    use windows::Win32::Graphics::Printing::GetDefaultPrinterW;

    let mut needed = 0u32;
    // The initial null-buffer call reports the character count.
    let _ = unsafe { GetDefaultPrinterW(None, &mut needed) };
    if needed == 0 {
        return None;
    }
    let mut buffer = vec![0u16; needed as usize];
    let ok = unsafe { GetDefaultPrinterW(Some(PWSTR(buffer.as_mut_ptr())), &mut needed) };
    if !ok.as_bool() {
        return None;
    }
    let end = buffer
        .iter()
        .position(|ch| *ch == 0)
        .unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..end]))
}

struct PrinterHandle(PRINTER_HANDLE);

impl Drop for PrinterHandle {
    fn drop(&mut self) {
        // The handle is returned by OpenPrinterW and is closed exactly once.
        unsafe {
            let _ = ClosePrinter(self.0);
        }
    }
}

pub fn print_raw(printer_name: &str, document_name: &str, bytes: &[u8]) -> Result<(), String> {
    if printer_name.trim().is_empty() {
        return Err("Choose a printer in Settings".into());
    }
    let mut name: Vec<u16> = printer_name.encode_utf16().chain([0]).collect();
    let mut handle = PRINTER_HANDLE::default();
    unsafe {
        OpenPrinterW(PCWSTR(name.as_mut_ptr()), &mut handle, None)
            .map_err(|e| format!("Could not open printer {printer_name:?}: {e}"))?;
    }
    let handle = PrinterHandle(handle);
    let mut doc: Vec<u16> = document_name.encode_utf16().chain([0]).collect();
    let mut datatype: Vec<u16> = "RAW".encode_utf16().chain([0]).collect();
    let info = DOC_INFO_1W {
        pDocName: PWSTR(doc.as_mut_ptr()),
        pOutputFile: PWSTR::null(),
        pDatatype: PWSTR(datatype.as_mut_ptr()),
    };
    let job = unsafe { StartDocPrinterW(handle.0, 1, &info) };
    if job == 0 {
        return Err(format!("Could not start a print job on {printer_name:?}"));
    }
    let page_started = unsafe { StartPagePrinter(handle.0) }.as_bool();
    if !page_started {
        unsafe {
            let _ = EndDocPrinter(handle.0);
        }
        return Err(format!("Could not start a print page on {printer_name:?}"));
    }
    let length = u32::try_from(bytes.len()).map_err(|_| "Print job is too large".to_owned())?;
    let mut written = 0u32;
    let write_ok =
        unsafe { WritePrinter(handle.0, bytes.as_ptr().cast(), length, &mut written) }.as_bool();
    let page_ok = unsafe { EndPagePrinter(handle.0) }.as_bool();
    let doc_ok = unsafe { EndDocPrinter(handle.0) }.as_bool();
    if !write_ok || written != length || !page_ok || !doc_ok {
        return Err(format!(
            "Printer {printer_name:?} did not accept the complete print job"
        ));
    }
    Ok(())
}
