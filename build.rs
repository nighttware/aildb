//! What is compiled beside the crate: with the feature `whisper`,
//! whisper.cpp from the sources of `vendor/whisper.cpp`, with the
//! functions of `src/transcribe/shim.cpp` that the engine of speech
//! calls. It is compiled with the headers of the ggml that
//! llama-cpp-sys-2 built and is linked with that one, so that the
//! executable has one ggml: whisper.cpp and llama.cpp each carry
//! theirs, and the two under the same names do not link.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(feature = "whisper")]
    whisper();
}

#[cfg(feature = "whisper")]
fn whisper() {
    for file in [
        "vendor/whisper.cpp/whisper.cpp",
        "vendor/whisper.cpp/whisper.h",
        "vendor/whisper.cpp/whisper-arch.h",
        "src/transcribe/shim.cpp",
        "vendor/silero-vad/ggml-silero-v5.1.2.bin",
    ] {
        println!("cargo:rerun-if-changed={file}");
    }
    // llama-cpp-sys-2 says where the package of its ggml is, for a
    // crate that would otherwise build a second one: lib/cmake or
    // lib64/cmake under the directory that has `include`
    let cmake = match std::env::var_os("DEP_LLAMA_GGML_CMAKE_DIR") {
        Some(dir) => std::path::PathBuf::from(dir),
        None => {
            println!(
                "cargo:warning=llama-cpp-sys-2 does not say where its ggml is (DEP_LLAMA_GGML_CMAKE_DIR), which the feature whisper is compiled with"
            );
            std::process::exit(1);
        }
    };
    let include = cmake.join("..").join("..").join("include");
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .include("vendor/whisper.cpp")
        .include(include)
        .define("WHISPER_VERSION", "\"1.8.3\"")
        .warnings(false)
        .file("vendor/whisper.cpp/whisper.cpp")
        .file("src/transcribe/shim.cpp")
        .compile("aildb_whisper");
}
