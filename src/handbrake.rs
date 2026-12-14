use super::*;

pub const PRESETS: &str = include_str!("handbrake-presets.txt");

fn choice<'a>(v: &'a V, key: &str, options: &[&str]) -> R<&'a str> {
    let value = s(v, key);
    if !options.contains(&value) {
        return Err(format!("HandBrake · opção inválida ({key})").into());
    }
    Ok(value)
}
fn number(v: &V, key: &str, min: u64, max: u64) -> R<String> {
    let n = v[key]
        .as_u64()
        .filter(|n| (min..=max).contains(n))
        .ok_or_else(|| format!("HandBrake · {key} ({min}–{max})"))?;
    Ok(n.to_string())
}
pub fn options(v: &V) -> R<(String, Vec<String>)> {
    let preset = s(v, "preset");
    if preset != "custom" {
        if !PRESETS.lines().any(|name| name == preset) {
            return Err("Perfil inválido".into());
        }
        let ext = if preset.contains(" MKV ") {
            "mkv"
        } else {
            "mp4"
        };
        return Ok((ext.into(), vec!["-Z".into(), preset.into()]));
    }
    let h = &v["hb"];
    let ext = choice(h, "format", &["mp4", "mkv", "webm"])?;
    let video = choice(
        h,
        "video",
        if ext == "webm" {
            &["VP9", "svt_av1", "svt_av1_10bit"]
        } else {
            &[
                "x264",
                "x265",
                "x265_10bit",
                "svt_av1",
                "svt_av1_10bit",
                "nvenc_h264",
                "nvenc_h265",
            ]
        },
    )?;
    let speed = choice(h, "speed", &["fast", "medium", "slow"])?;
    let speed = if video.starts_with("svt_") {
        match speed {
            "fast" => "9",
            "slow" => "5",
            _ => "7",
        }
    } else {
        speed
    };
    let mut args = vec![
        "-f".into(),
        format!("av_{ext}"),
        "-e".into(),
        video.into(),
        "--encoder-preset".into(),
        speed.into(),
    ];
    macro_rules! add {($($a:expr),+)=>{{$(args.push(($a).to_string());)+}}}
    if video == "x264" {
        for (key, flag, values) in [
            ("tune","--encoder-tune",&["film","animation","grain","stillimage","fastdecode","zerolatency"][..]),
            ("profile","--encoder-profile",&["baseline","main","high"][..]),
        ] {
            if !matches!(s(h,key), "" | "auto") { add!(flag,choice(h,key,values)?) }
        }
    }
    if h["align"] == true { add!("--align-av") }
    if h["segment"] == true {
        add!("--start-at",format!("seconds:{}",number(h,"start",0,604800)?));
        add!("--stop-at",format!("seconds:{}",number(h,"duration",1,604800)?));
    }
    match choice(h, "control", &["quality", "bitrate"])? {
        "quality" => add!("-q", number(h, "quality", 0, 51)?),
        _ => {
            add!("-b", number(h, "kbps", 100, 200000)?);
            if h["twoPass"] == true && matches!(video, "x264" | "x265" | "x265_10bit" | "VP9") {
                add!("--multi-pass");
                if h["turbo"] == true && video != "VP9" {add!("--turbo")}
            }
        }
    }
    if h["limitWidth"] == true {add!("-X",number(h,"width",32,16384)?)}
    let height = choice(
        h,
        "height",
        &["source", "2160", "1440", "1080", "720", "576", "480", "360"],
    )?;
    if height != "source" {
        add!("-Y", height)
    }
    let fps = choice(
        h,
        "fps",
        &[
            "source", "23.976", "24", "25", "29.97", "30", "48", "50", "59.94", "60", "120",
        ],
    )?;
    if fps != "source" {
        add!("-r", fps)
    }
    add!(if h["cfr"] == true {
        "--cfr"
    } else if fps == "source" {
        "--vfr"
    } else {
        "--pfr"
    });
    if s(h,"crop")=="custom" {
        let sides=["top","bottom","left","right"].map(|k|number(h,k,0,8192))
            .into_iter().collect::<R<Vec<_>>>()?;
        add!("--crop-mode","custom","--crop",sides.join(":"))
    } else {
        add!("--crop-mode",choice(h, "crop", &["auto", "conservative", "none"])?)
    }
    if !matches!(s(h,"sharp"),""|"none") {
        add!(format!("--unsharp={}",choice(h,"sharp",&["ultralight","light","medium","strong"])?))
    }
    let angle = choice(h, "angle", &["0", "90", "180", "270"])?;
    if angle != "0" || h["flip"] == true {
        add!(format!(
            "--rotate=angle={angle}:hflip={}",
            u8::from(h["flip"] == true)
        ))
    }
    if h["gray"] == true {
        add!("--grayscale")
    }
    if h["decomb"] == true {
        add!("--comb-detect", "--decomb")
    }
    let denoise = choice(
        h,
        "noise",
        &["none", "ultralight", "light", "medium", "strong"],
    )?;
    if denoise != "none" {
        add!(format!("--hqdn3d={denoise}"))
    }
    if ext == "mp4" && h["web"] == true {
        add!("--optimize")
    }
    if h["meta"] == true {
        add!("--keep-metadata")
    }
    if h["chapters"] == true {
        add!("--markers")
    }
    let track = choice(
        h,
        "audio",
        &["none", "1", "2", "3", "4", "5", "6", "7", "8", "all"],
    )?;
    if track == "all" {
        add!("--all-audio")
    } else {
        add!("-a", track)
    }
    if track != "none" {
        if !matches!(s(h,"rate"),""|"auto") {
            add!("-R",choice(h,"rate",&["32","44.1","48"])?)
        }
        if !h["gain"].is_null() {
            let gain=h["gain"].as_i64().filter(|n|(-20..=20).contains(n)).ok_or("HandBrake · dB")?;
            if gain!=0 {add!("--gain",gain)}
        }
        let codec = choice(
            h,
            "codec",
            match ext {
                "mp4" => &["av_aac", "ac3", "mp3"],
                "webm" => &["opus", "vorbis"],
                _ => &["av_aac", "ac3", "mp3", "opus", "flac16"],
            },
        )?;
        add!(
            "-E",
            codec,
            "-6",
            choice(h, "mix", &["mono", "stereo", "5point1"])?
        );
        if codec != "flac16" {
            add!(
                "-B",
                choice(h, "ab", &["96", "128", "160", "192", "256", "320", "448"])?
            );
        }
    }
    let sub = choice(h, "sub", &["none", "1", "2", "3", "4", "5", "6", "7", "8"])?;
    add!("-s", sub);
    if sub != "none" {
        if h["burn"] == true || ext == "webm" {
            add!("--subtitle-burned=1")
        } else {
            add!("--subtitle-burned=none");
            if h["defaultSub"] == true {add!("--subtitle-default=1")}
        }
    }
    Ok((ext.into(), args))
}
