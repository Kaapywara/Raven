use url::Url;

use crate::domain::models::Platform;

const DIRECT_MEDIA_EXTENSIONS: &[&str] = &[
    ".mp4", ".webm", ".mkv", ".mov", ".m4v", ".mp3", ".wav", ".m4a", ".ogg", ".flac", ".gif",
    ".jpg", ".jpeg", ".png", ".webp",
];

pub fn looks_like_direct_media(url: &Url) -> bool {
    let path = url.path().to_ascii_lowercase();
    DIRECT_MEDIA_EXTENSIONS
        .iter()
        .any(|ext| path.ends_with(ext))
}

pub fn detect_platform(url: &Url) -> Platform {
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();

    if host == "pin.it"
        || host == "pinterest.com"
        || host.ends_with(".pinterest.com")
        || host.ends_with(".pinimg.com")
    {
        return Platform::Pinterest;
    }

    if host == "youtu.be"
        || host == "youtube.com"
        || host.ends_with(".youtube.com")
        || host == "youtube-nocookie.com"
    {
        return Platform::Youtube;
    }

    if host == "instagram.com" || host.ends_with(".instagram.com") || host == "instagr.am" {
        return Platform::Instagram;
    }

    if host == "tiktok.com" || host.ends_with(".tiktok.com") || host == "vm.tiktok.com" {
        return Platform::Tiktok;
    }

    if host == "reddit.com" || host.ends_with(".reddit.com") || host == "redd.it" {
        return Platform::Reddit;
    }

    if host == "x.com"
        || host.ends_with(".x.com")
        || host == "twitter.com"
        || host.ends_with(".twitter.com")
    {
        return Platform::X;
    }

    if looks_like_direct_media(url) {
        return Platform::DirectHttp;
    }

    Platform::Generic
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_known_platforms() {
        assert_eq!(
            detect_platform(&Url::parse("https://pin.it/xfxYDj93E").unwrap()),
            Platform::Pinterest
        );
        assert_eq!(
            detect_platform(&Url::parse("https://br.pinterest.com/pin/12345/").unwrap()),
            Platform::Pinterest
        );
        assert_eq!(
            detect_platform(&Url::parse("https://www.youtube.com/watch?v=dQw4w9WgXcQ").unwrap()),
            Platform::Youtube
        );
        assert_eq!(
            detect_platform(&Url::parse("https://example.com/media/flower.mp4").unwrap()),
            Platform::DirectHttp
        );
    }
}
