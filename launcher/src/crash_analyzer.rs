use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct CrashDiagnosis {
    pub title: String,
    pub description: String,
    pub recommendation: String,
    pub log_snippet: String,
}

pub fn analyze_post_game(base_dir: &Path, exit_code: Option<i32>) -> Option<CrashDiagnosis> {
    // If exit code is 0 (normal exit), check if there were severe texture warnings
    let log_path = base_dir.join("gow3_log.txt");
    let log_content = if log_path.is_file() {
        fs::read_to_string(&log_path).unwrap_or_default()
    } else {
        String::new()
    };

    let tail_lines: Vec<&str> = log_content.lines().rev().take(100).collect();
    let tail_str = tail_lines.iter().rev().cloned().collect::<Vec<&str>>().join("\n");

    // 1. Check for Broken Vulkan Layers (lsfg-vk / Lossless Scaling)
    if tail_str.contains("lsfg-vk") && (tail_str.contains("shader DLL does not exist") || tail_str.contains("Failed to create swapchain") || tail_str.contains("ErrorInitializationFailed")) {
        return Some(CrashDiagnosis {
            title: "💥 Hatalı Vulkan Katmanı Algılandı (lsfg-vk / Lossless Scaling)".to_string(),
            description: "Sisteminizde kurulu harici 'lsfg-vk' Vulkan katmanı, Lossless Scaling shader DLL dosyasını bulamadığı için ekran penceresini (swapchain) kilitledi ve oyunu çökertti.".to_string(),
            recommendation: "Launcher bu hatalı lsfg-vk katmanını otomatik engeller. Manuel olarak 'VK_LOADER_LAYERS_DISABLE=\"*lsfg*\"' ortam değişkenini kullanabilir veya '~/.config/lsfg-vk/conf.toml' içindeki Lossless.dll dosya yolunu düzeltebilirsiniz.".to_string(),
            log_snippet: extract_relevant_snippet(&tail_str, "lsfg-vk"),
        });
    }

    // 2. Check for Incompatible XML Resolution Patch Segfault (0x1f0b3a)
    if tail_str.contains("0x1f0b3a") || tail_str.contains("0x2000003") {
        return Some(CrashDiagnosis {
            title: "💥 Uyumsuz EBOOT Çözünürlük Yaması Algılandı".to_string(),
            description: "Oyunun eski XML tabanlı çözünürlük yaması eboot ikili kodunu bozduğu için motor başlatılırken çöktü.".to_string(),
            recommendation: "Launcher'ın yeni sürümü çözünürlük ölçeklemeyi GPU kütüphanesi (FSR 1.0) üzerinden donanımsal yapar. Launcher'ı güncelleyin.".to_string(),
            log_snippet: extract_relevant_snippet(&tail_str, "0x1f0b3a"),
        });
    }

    // Check for Magic / Combat Pool Crash (0x2de2d2)
    if tail_str.contains("0x2de2d2") {
        return Some(CrashDiagnosis {
            title: "💥 Büyü / Savaş Olay Havuzu Çökmesi Algılandı (0x2de2d2)".to_string(),
            description: "Büyü kullanırken veya yoğun savaş sahnelerinde oyun motorunun olay düğüm havuzu (128 eleman) tükendiği için boş bellek adresi (0x10) referans alınarak çöktü.".to_string(),
            recommendation: "v1.7 sürümündeki evrensel bellek havuzu genişletmesi ve NULL koruması bu sorunu çözer. Launcher'ı güncelleyip oyunu tekrar başlatın.".to_string(),
            log_snippet: extract_relevant_snippet(&tail_str, "0x2de2d2"),
        });
    }

    // Check for Intro Transition / Memory Pool Crash (0x2c54b2)
    if tail_str.contains("0x2c54b2") {
        return Some(CrashDiagnosis {
            title: "💥 Giriş İntrosu / Sahne Geçiş Çökmesi Algılandı (0x2c54b2)".to_string(),
            description: "Oyun motorunun olay havuzu (128 eleman) yüksek kare hızında veya introyu geçerken tükendiği için boş bellek adresi (0x10) referans alınarak çöktü.".to_string(),
            recommendation: "v1.7 sürümündeki 'Bug Fix - Intro Crash Fix' yaması havuzu 2048'e çıkarıp otomatik genişletme ve güvenli NULL kontrolü ekler. Launcher'ı güncelleyip oyunu tekrar başlatın.".to_string(),
            log_snippet: extract_relevant_snippet(&tail_str, "0x2c54b2"),
        });
    }

    // Check for Vulkan Scheduler Device Lost (SubmitExecution / Assertion Failed)
    if tail_str.contains("vk_scheduler.cpp:465 SubmitExecution") || tail_str.contains("Device lost during submit") {
        return Some(CrashDiagnosis {
            title: "💥 Vulkan Grafik Teslimat Hatası (Device Lost)".to_string(),
            description: "Vulkan grafik komutları GPU'ya teslim edilirken sürücü zaman aşımına uğradı veya ölçekleyici (Upscaler/FSR) çakışması yaşandı.".to_string(),
            recommendation: "v1.7 sürümünde Native 1080p ve çözünürlük ölçekleyici ortam değişkenleri düzeltilmiştir. Launcher'ı güncelleyip grafik profilini 'Dengeli (Native 1080p)' seçeneğine ayarlayarak oyunu başlatın.".to_string(),
            log_snippet: extract_relevant_snippet(&tail_str, "SubmitExecution"),
        });
    }

    // 2. Check for Incomplete Haswell/Intel iGPU on hybrid laptops
    if tail_str.contains("Haswell Vulkan support is incomplete") || (tail_str.contains("MESA-INTEL") && tail_str.contains("DepthStencilAttachment")) {
        return Some(CrashDiagnosis {
            title: "⚠️ Uyumsuz Dahili Intel GPU (Haswell / Eski iGPU)".to_string(),
            description: "Oyun, modern Vulkan özelliklerini desteklemeyen eski Intel Haswell dahili ekran kartında çalıştırılmış. Harici 2GB ekran kartınız (NVIDIA/AMD) devreye girmemiş.".to_string(),
            recommendation: "Launcher harici GPU'yu otomatik seçmeye çalışır. Manuel başlatmak için NVIDIA'da 'prime-run ./gow3-launcher' veya '__NV_PRIME_RENDER_OFFLOAD=1 __GLX_VENDOR_LIBRARY_NAME=nvidia ./gow3-launcher', AMD'de 'DRI_PRIME=1 ./gow3-launcher' komutunu kullanın.".to_string(),
            log_snippet: extract_relevant_snippet(&tail_str, "Haswell"),
        });
    }

    // 3. Check for Swapchain Creation Failure
    if tail_str.contains("Failed to create swapchain") || tail_str.contains("vk_swapchain.cpp") {
        return Some(CrashDiagnosis {
            title: "💥 Vulkan Swapchain (Görüntü Çıkışı) Başlatılamadı".to_string(),
            description: "Grafik kartı sürücüsü veya araya giren harici bir Vulkan katmanı oyunun pencere/ekran yüzeyini oluşturmasını engelledi.".to_string(),
            recommendation: "Harici Vulkan katmanlarını kapatın, GPU sürücülerinizi güncelleyin ve tam ekran modunu pencereli moda alarak tekrar deneyin.".to_string(),
            log_snippet: extract_relevant_snippet(&tail_str, "swapchain"),
        });
    }

    // 4. Check for Out of Memory
    if tail_str.contains("VK_ERROR_OUT_OF_DEVICE_MEMORY") || tail_str.contains("Out of memory") || tail_str.contains("dmem out of memory") {
        return Some(CrashDiagnosis {
            title: "💥 Bellek / VRAM Yetersizliği Algılandı".to_string(),
            description: "Ekran kartının grafik belleği (VRAM) veya misafir sistem belleği tükendiği için oyun çöktü.".to_string(),
            recommendation: "Launcher üzerinden 'Doku Havuzu (VRAM GC)' bütçesini 4096 MB seviyesine düşürün ve arka plandaki uygulamaları kapatın.".to_string(),
            log_snippet: extract_relevant_snippet(&tail_str, "OUT_OF_DEVICE_MEMORY"),
        });
    }

    // 2. Check for Vulkan Device Lost
    if tail_str.contains("VK_ERROR_DEVICE_LOST") {
        return Some(CrashDiagnosis {
            title: "💥 GPU Sürücüsü Yanıt Vermeyi Kesti (Device Lost)".to_string(),
            description: "Vulkan grafik katmanı ekran kartıyla bağlantısını kaybetti. Aşırı yüklenme veya sürücü kilitlenmesi meydana gelmiş olabilir.".to_string(),
            recommendation: "NVIDIA sürücülerinizin güncel olduğundan emin olun ve varsa GPU hız aşırtmasını (overclock) kapatın.".to_string(),
            log_snippet: extract_relevant_snippet(&tail_str, "DEVICE_LOST"),
        });
    }

    // Check for GPU PM4 / Liverpool Packet Overrun or Assertion
    if tail_str.contains("packet length exceeds remaining submission size")
        || tail_str.contains("Unimplemented PM4")
        || (tail_str.contains("liverpool.cpp") && tail_str.contains("Unreachable code"))
    {
        return Some(CrashDiagnosis {
            title: "💥 GPU Komut Akışı (PM4 / Liverpool) Aşım Hatası".to_string(),
            description: "GPU komut işlemcisine (Liverpool) iletilen PM4 paket uzunluğu tahsis edilen teslimat boyutunu aştı. Ara bellek kopyalaması (GOW3_COPY_GPU_BUFFERS) paket sınırlarında uyuşmazlığa yol açtı.".to_string(),
            recommendation: "Ara GPU bellek kopyalaması güvenli şekilde kapatılmıştır. Oyunu tekrar başlatabilirsiniz.".to_string(),
            log_snippet: extract_relevant_snippet(&tail_str, "liverpool.cpp"),
        });
    }

    // 3. Check for Texture Readback Glitch
    if tail_str.contains("Readback failed") || tail_str.contains("stale_readback") || tail_str.contains("readbackLinearImages failed") {
        return Some(CrashDiagnosis {
            title: "⚠️ Doku (Texture) Okuma Hatası Algılandı".to_string(),
            description: "GPU'dan sistem belleğine doku transferi sırasında gecikme veya veri bozulması yaşandı (Altın sarısı doku hatası belirtisi).".to_string(),
            recommendation: "Launcher üzerinde 'Doku Bozulması ve Sararma Önleme (Instant Readbacks)' ve 'Asenkron Geri Okuma (Önerilen)' seçeneklerinin AÇIK olduğundan emin olun.".to_string(),
            log_snippet: extract_relevant_snippet(&tail_str, "readback"),
        });
    }

    // NVIDIA Vulkan Driver Dynamic Rendering / VRAM Sınırı Çökmesi (libnvidia-glcore / EndRendering / 0x108)
    if (tail_str.contains("libnvidia-glcore") || tail_str.contains("EndRendering"))
        && (tail_str.contains("0x108") || tail_str.contains("FlushBarriers") || tail_str.contains("DispatchRecord"))
    {
        return Some(CrashDiagnosis {
            title: "💥 NVIDIA Vulkan Sürücü Çökmesi (Dynamic Rendering / VRAM Sınırı)".to_string(),
            description: "NVIDIA Vulkan sürücüsü (libnvidia-glcore), sahne bariyerleri boşaltılırken (FlushBarriers -> EndRendering) VRAM yetersizliği veya komut senkronizasyonu hatası nedeniyle çöktü (Hata adresi: 0x108). Bu durum özellikle 8 GB ekran kartlarında doku temizleme bütçesi aşırı yüksek seçildiğinde veya çoklu iş parçacığı çakışmasında meydana gelir.".to_string(),
            recommendation: "1. Launcher üzerinden 'Doku Havuzu (VRAM GC)' ayarını 5120 MB veya 4096 MB olarak seçin (8 GB kartlar için güvenli sınır).\n2. Launcher v2.0 güncellemesiyle anlık geri okuma senkronizasyonu ve otomatik taşma koruması devrededir. Oyunu tekrar başlatabilirsiniz.".to_string(),
            log_snippet: extract_relevant_snippet(&tail_str, "libnvidia-glcore"),
        });
    }

    // General NVIDIA driver crash
    if tail_str.contains("libnvidia-glcore") {
        return Some(CrashDiagnosis {
            title: "💥 NVIDIA Grafik Sürücüsü Hatası (libnvidia-glcore)".to_string(),
            description: "NVIDIA Vulkan sürücüsü grafik komutlarını işlerken beklenmedik bir hata ile kapandı.".to_string(),
            recommendation: "Ekran kartı sürücünüzün güncel olduğundan emin olun, VRAM GC bütçesini 4096-5120 MB seviyesine çekin ve arka plandaki diğer GPU uygulamalarını kapatın.".to_string(),
            log_snippet: extract_relevant_snippet(&tail_str, "libnvidia-glcore"),
        });
    }

    // 4. Check for Missing Shared Dynamic Libraries (libavcodec, libfmt, libZydis, etc.)
    if tail_str.contains("error while loading shared libraries:") || tail_str.contains("cannot open shared object file") {
        let missing_lib = extract_missing_library(&tail_str);
        let lib_display = missing_lib.as_deref().unwrap_or("Bilinmeyen Kütüphane");
        return Some(CrashDiagnosis {
            title: format!("💥 Eksik Dinamik Kütüphane Algılandı ({})", lib_display),
            description: format!("Oyun motoru başlatılırken sistemde veya 'bin/lib' dizininde '{}' kütüphanesi bulunamadığı için çalıştırılamadı.", lib_display),
            recommendation: "Launcher'ın güncel sürümünü (LD_LIBRARY_PATH içeren) kullandığınızdan emin olun. 'bin/lib' ve 'bin/gpu' dizinlerinde kütüphanelerin mevcut olduğunu kontrol edin veya Launcher'ı yeniden başlatın.".to_string(),
            log_snippet: extract_relevant_snippet(&tail_str, "shared libraries"),
        });
    }

    // 5. Check for Permission Denied (Exit Code 126 or Permission Denied in log)
    if exit_code == Some(126) || tail_str.contains("Permission denied") {
        return Some(CrashDiagnosis {
            title: "💥 Çalıştırma İzni Reddedildi (Permission Denied)".to_string(),
            description: "Oyun motoru ('bin/gow3-probe' veya 'bin/spartanport-probe') veya kütüphaneleri için çalıştırma izni (+x) bulunmuyor.".to_string(),
            recommendation: "Terminalde 'chmod +x bin/gow3-probe bin/spartanport-probe gow3-launcher' komutunu çalıştırarak gerekli izinleri verin.".to_string(),
            log_snippet: extract_relevant_snippet(&tail_str, "Permission denied"),
        });
    }

    // 6. Check for Binary / Executable Not Found (Exit Code 127)
    if exit_code == Some(127) {
        return Some(CrashDiagnosis {
            title: "💥 Oyun Motoru Bulunamadı (Exit Code 127)".to_string(),
            description: "Oyun motoru ikili dosyası ('bin/gow3-probe' veya 'bin/spartanport-probe') belirtilen yolda bulunamadı veya bağımlılıkları yüklenemedi.".to_string(),
            recommendation: "Oyun motoru dosyalarının 'bin/' klasöründe eksiksiz mevcut olduğunu kontrol edin veya Launcher üzerinden motoru yeniden indirin.".to_string(),
            log_snippet: tail_lines.iter().rev().take(10).cloned().collect::<Vec<&str>>().join("\n"),
        });
    }

    // 7. Check for Missing Game Files or Mount Failure
    if tail_str.contains("Failed to mount") || tail_str.contains("eboot.bin: No such file") || tail_str.contains("eboot.bin not found") {
        return Some(CrashDiagnosis {
            title: "💥 Oyun Dosyaları veya EBOOT Okunamadı".to_string(),
            description: "Oyunun ana veri klasörü (CUSA01715) veya eboot.bin dosyası bulunamadı ya da açılamadı.".to_string(),
            recommendation: "Launcher ayarlarından CUSA01715 oyun dizininin doğru seçildiğinden ve eboot.bin dosyasının klasörde bulunduğundan emin olun.".to_string(),
            log_snippet: extract_relevant_snippet(&tail_str, "mount"),
        });
    }

    // 8. Check for Unresolved Symbol / Linker Error
    if tail_str.contains("symbol lookup error") || tail_str.contains("undefined symbol") || tail_str.contains("Failed to resolve import") {
        return Some(CrashDiagnosis {
            title: "💥 Sembol Çözümleme Hatası (Symbol Lookup Error)".to_string(),
            description: "Oyun motoru veya kütüphaneler arasında içe aktarılan bir fonksiyon sembolü çözümlenemedi.".to_string(),
            recommendation: "Kullanılan motor sürümünün oyun sürümü (CUSA01715) ile tam uyumlu olduğundan emin olun veya motoru güncelleyin.".to_string(),
            log_snippet: extract_relevant_snippet(&tail_str, "symbol"),
        });
    }

    // 9. Check for Vulkan Pipeline or Shader Compilation Error
    if tail_str.contains("VK_ERROR_INITIALIZATION_FAILED") || tail_str.contains("Pipeline compilation failed") || tail_str.contains("Shader compilation failed") {
        return Some(CrashDiagnosis {
            title: "💥 Vulkan Pipeline / Shader Derleme Hatası".to_string(),
            description: "Grafik sürücüsü oyunun grafik boru hattını veya gölgelendiricisini derlerken hata verdi.".to_string(),
            recommendation: "Vulkan grafik sürücülerinizin güncel olduğundan emin olun ve shader önbelleğini sıfırlayıp oyunu tekrar başlatın.".to_string(),
            log_snippet: extract_relevant_snippet(&tail_str, "Pipeline"),
        });
    }

    // 10. Check for Assertion Failure
    if tail_str.contains("Assertion failed") || tail_str.contains("assertion failed") || tail_str.contains("Unreachable code") {
        return Some(CrashDiagnosis {
            title: "💥 Motor Doğrulama Hatası (Assertion Failed)".to_string(),
            description: "Oyun motoru veya emülasyon katmanı dahili bir doğrulama kontrolü başarısız olduğu için durduruldu.".to_string(),
            recommendation: "gow3_log.txt dosyasındaki son hata satırını inceleyin. Grafik ayarlarını varsayılana sıfırlamayı veya shader önbelleğini temizlemeyi deneyin.".to_string(),
            log_snippet: extract_relevant_snippet(&tail_str, "assert"),
        });
    }

    // 11. Check for Segmentation Fault (SIGSEGV / Signal 11 / Exit code 139)
    if tail_str.contains("SIGSEGV") || tail_str.contains("Host fault (signal 11)") || exit_code == Some(139) || exit_code == Some(11) {
        return Some(CrashDiagnosis {
            title: "💥 Bellek Erişim Hatası (Segmentation Fault / Signal 11)".to_string(),
            description: "Oyun motoru geçersiz bir bellek adresine erişmeye çalıştı ve işletim sistemi tarafından durduruldu.".to_string(),
            recommendation: "Bu hata oyun motorunun belirli bir sahneyi işlerken bellek sınırına ulaşmasından kaynaklanabilir. VRAM GC bütçesini 4096-5120 MB seviyesine ayarlamayı veya grafik profilini 'Dengeli (Native 1080p)' moduna almayı deneyin.".to_string(),
            log_snippet: tail_lines.into_iter().rev().take(15).collect::<Vec<&str>>().join("\n"),
        });
    }

    // 12. Generic Non-Zero Exit Code Fallback
    if exit_code.is_some() && exit_code != Some(0) {
        let code_str = exit_code.map(|c| c.to_string()).unwrap_or_else(|| "Bilinmeyen".to_string());
        return Some(CrashDiagnosis {
            title: format!("💥 Oyun Beklenmedik Şekilde Kapandı (Çıkış Kodu: {})", code_str),
            description: "Oyun motoru beklenmeyen bir hata ile kapandı veya sistem tarafından sonlandırıldı.".to_string(),
            recommendation: "Sorunun kesin nedenini belirlemek için gow3_log.txt dosyasının son satırlarını kontrol edin veya grafik ayarlarını varsayılana sıfırlayın.".to_string(),
            log_snippet: tail_lines.into_iter().rev().take(15).collect::<Vec<&str>>().join("\n"),
        });
    }

    None
}

fn extract_relevant_snippet(log: &str, keyword: &str) -> String {
    let mut snippet = Vec::new();
    let lines: Vec<&str> = log.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        if line.to_lowercase().contains(&keyword.to_lowercase()) {
            let start = i.saturating_sub(2);
            let end = (i + 4).min(lines.len());
            for l in &lines[start..end] {
                snippet.push(*l);
            }
            break;
        }
    }
    if snippet.is_empty() {
        lines.iter().rev().take(8).cloned().collect::<Vec<&str>>().join("\n")
    } else {
        snippet.join("\n")
    }
}

fn extract_missing_library(tail_str: &str) -> Option<String> {
    for line in tail_str.lines() {
        if let Some(pos) = line.find("error while loading shared libraries:") {
            let rest = &line[pos + "error while loading shared libraries:".len()..];
            if let Some(colon_pos) = rest.find(':') {
                let lib = rest[..colon_pos].trim();
                if !lib.is_empty() {
                    return Some(lib.to_string());
                }
            }
        }
        if let Some(pos) = line.find("cannot open shared object file") {
            let before = &line[..pos];
            if let Some(colon_pos) = before.rfind(':') {
                let candidate = before[colon_pos + 1..].trim();
                if !candidate.is_empty() && (candidate.ends_with(".so") || candidate.contains(".so.")) {
                    return Some(candidate.to_string());
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_diagnose_nvidia_endrendering_crash() {
        let temp_dir = std::env::temp_dir().join("gow3_crash_test_nvidia");
        let _ = fs::create_dir_all(&temp_dir);
        let log_content = r#"
Host fault (signal 11) in /usr/lib/libnvidia-glcore.so.615.78.08+0xd60b72 (?), address 0x108
  #2 /usr/lib/libnvidia-glcore.so.615.78.08+0xd60b72 (?)
  #3 /usr/lib/libnvidia-glcore.so.615.78.08+0xd56693 (?)
  #4 .../gow3-linux/bin/lib/libgow3gpu.so+0x31ec70 (_ZN6Vulkan9Scheduler12EndRenderingEv)
  #5 .../gow3-linux/bin/lib/libgow3gpu.so+0x2fb5d4 (_ZN6Vulkan7Runtime13FlushBarriersEv)
  #6 .../gow3-linux/bin/lib/libgow3gpu.so+0x2d98e5 (_ZN6Vulkan10Rasterizer14DispatchRecordEPKNS_15ComputePipelineE)
  #7 .../gow3-linux/bin/lib/libgow3gpu.so+0x2f02a0 (_ZN6Vulkan10Rasterizer13RunDrawPacketEPvPKhj)
"#;
        fs::write(temp_dir.join("gow3_log.txt"), log_content).unwrap();
        let diag = analyze_post_game(&temp_dir, Some(11)).expect("Should diagnose NVIDIA EndRendering crash");
        assert!(diag.title.contains("NVIDIA Vulkan Sürücü Çökmesi"));
        assert!(diag.recommendation.contains("5120 MB"));
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_diagnose_liverpool_pm4_packet_crash() {
        let temp_dir = std::env::temp_dir().join("gow3_crash_test_pm4");
        let _ = fs::create_dir_all(&temp_dir);
        let log_content = r#"
GPU [Lib.GnmDriver] <Error> liverpool.cpp:66 NextPacket: : packet length exceeds remaining submission size. Packet dword count=18, remaining submission dwords=8
GPU [Debug] <Critical> liverpool.cpp:745 ProcessGraphics: Unreachable code!
Unimplemented PM4 type 0, base reg: 0, size: 1
STOP: GPU library assertion failed (see GPU log above)
"#;
        fs::write(temp_dir.join("gow3_log.txt"), log_content).unwrap();
        let diag = analyze_post_game(&temp_dir, Some(1)).expect("Should diagnose PM4 packet overrun crash");
        assert!(diag.title.contains("GPU Komut Akışı (PM4 / Liverpool)"));
        assert!(diag.recommendation.contains("kapatılmıştır"));
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_diagnose_missing_shared_library() {
        let temp_dir = std::env::temp_dir().join("gow3_crash_test_shlib");
        let _ = fs::create_dir_all(&temp_dir);
        let log_content = r#"
Patches: CUSA01715; 29 writes from ['Bug Fix - Texture Corruption Fix', 'Frame Rate Patch - 144 FPS']
/home/screamangel/İndirilenler/GOW3 Emu Linux/gow3-linux/bin/gow3-probe: error while loading shared libraries: libavcodec.so.60: cannot open shared object file: No such file or directory
"#;
        fs::write(temp_dir.join("gow3_log.txt"), log_content).unwrap();
        let diag = analyze_post_game(&temp_dir, Some(127)).expect("Should diagnose missing shared library");
        assert!(diag.title.contains("libavcodec.so.60"), "Title should contain missing library name");
        assert!(diag.description.contains("libavcodec.so.60"));
        assert!(!diag.recommendation.contains("144 Hz"), "Recommendation must NEVER blame 144 Hz for missing libraries");
        assert!(diag.recommendation.contains("LD_LIBRARY_PATH"));
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_diagnose_permission_denied() {
        let temp_dir = std::env::temp_dir().join("gow3_crash_test_perm");
        let _ = fs::create_dir_all(&temp_dir);
        fs::write(temp_dir.join("gow3_log.txt"), "bin/gow3-probe: Permission denied\n").unwrap();
        let diag = analyze_post_game(&temp_dir, Some(126)).expect("Should diagnose permission denied");
        assert!(diag.title.contains("Permission Denied"));
        assert!(diag.recommendation.contains("chmod +x"));
        assert!(!diag.recommendation.contains("144 Hz"));
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_diagnose_generic_crash_no_144hz_blame() {
        let temp_dir = std::env::temp_dir().join("gow3_crash_test_generic");
        let _ = fs::create_dir_all(&temp_dir);
        let log_content = "Some random application crash occurred\nLine 2\nLine 3\n";
        fs::write(temp_dir.join("gow3_log.txt"), log_content).unwrap();
        let diag = analyze_post_game(&temp_dir, Some(1)).expect("Should diagnose generic crash");
        assert!(diag.title.contains("Çıkış Kodu: 1"));
        assert!(!diag.recommendation.contains("144 Hz"), "Generic crash recommendation must not blame 144 Hz");
        assert!(diag.recommendation.contains("gow3_log.txt"));
        let _ = fs::remove_dir_all(&temp_dir);
    }
}
