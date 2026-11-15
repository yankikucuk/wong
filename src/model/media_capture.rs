//! Camera and microphone in use (project decision 57, ADR 0036 "Camera
//! and microphone in use").
//!
//! A page that was allowed the camera or the microphone keeps it until
//! it lets go. While it holds one, its tab shows it, the tab never goes
//! to sleep, and the user can take the device away from the page.
//!
//! WebKit reports, per web view and per device, whether the page
//! captures ([`DeviceState`]). This module is what follows from the two
//! states: what the tab shows, whether it counts as capturing and which
//! "Stop" commands its menu has. Pure and tested; the window reads the
//! states from the web view (`ui::browser_window::tab_capture`).

use crate::localization::Text;

/// What a page does with one device, as WebKit reports it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeviceState {
    /// The page does not capture from the device.
    #[default]
    Idle,
    /// The page captures: picture or sound reaches it.
    Active,
    /// The page holds a capture that is paused: nothing reaches it now,
    /// but it was not given up and can go on.
    Muted,
}

impl DeviceState {
    /// The state for WebKit's number (`WKMediaCaptureState`): 0 none,
    /// 1 active, 2 muted. A number wong does not know counts as active:
    /// showing a capture that is not there is the safer mistake.
    pub fn from_webkit(raw: isize) -> DeviceState {
        match raw {
            0 => DeviceState::Idle,
            2 => DeviceState::Muted,
            _ => DeviceState::Active,
        }
    }

    /// Whether the page holds the device, capturing now or paused.
    pub fn is_held(self) -> bool {
        self != DeviceState::Idle
    }
}

/// A device a page can capture from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Camera,
    Microphone,
}

impl Device {
    /// The words of the tab menu's item that stops the device.
    pub fn stop_title(self) -> Text {
        match self {
            Device::Camera => Text::MenuStopCamera,
            Device::Microphone => Text::MenuStopMicrophone,
        }
    }
}

/// What a tab's page holds of camera and microphone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TabCapture {
    pub camera: DeviceState,
    pub microphone: DeviceState,
}

/// What a tab shows next to its title, and the address field for the
/// selected tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureIndicator {
    /// Neither device is held: nothing is shown.
    None,
    Camera,
    Microphone,
    CameraAndMicrophone,
}

impl CaptureIndicator {
    /// What the indicator says (tooltip and spoken label); `None` when
    /// nothing is shown.
    pub fn description(self) -> Option<Text> {
        match self {
            CaptureIndicator::None => None,
            CaptureIndicator::Camera => Some(Text::TabCameraInUse),
            CaptureIndicator::Microphone => Some(Text::TabMicrophoneInUse),
            CaptureIndicator::CameraAndMicrophone => Some(Text::TabCameraAndMicrophoneInUse),
        }
    }

    /// What a click on the indicator does, in words.
    pub fn stop_title(self) -> Option<Text> {
        match self {
            CaptureIndicator::None => None,
            CaptureIndicator::Camera => Some(Text::MenuStopCamera),
            CaptureIndicator::Microphone => Some(Text::MenuStopMicrophone),
            CaptureIndicator::CameraAndMicrophone => Some(Text::MenuStopCameraAndMicrophone),
        }
    }
}

impl TabCapture {
    /// The capture for WebKit's two numbers.
    pub fn from_webkit(camera: isize, microphone: isize) -> TabCapture {
        TabCapture {
            camera: DeviceState::from_webkit(camera),
            microphone: DeviceState::from_webkit(microphone),
        }
    }

    /// Whether the page holds a device. A paused capture counts: the
    /// page did not give the device up, and a tab that went to sleep
    /// would end a call the user only put on hold.
    pub fn is_capturing(self) -> bool {
        self.camera.is_held() || self.microphone.is_held()
    }

    /// What the tab shows.
    pub fn indicator(self) -> CaptureIndicator {
        match (self.camera.is_held(), self.microphone.is_held()) {
            (false, false) => CaptureIndicator::None,
            (true, false) => CaptureIndicator::Camera,
            (false, true) => CaptureIndicator::Microphone,
            (true, true) => CaptureIndicator::CameraAndMicrophone,
        }
    }

    /// The devices the tab's menu offers to stop: the ones the page
    /// holds, camera first.
    pub fn held_devices(self) -> Vec<Device> {
        let mut devices = Vec::new();
        if self.camera.is_held() {
            devices.push(Device::Camera);
        }
        if self.microphone.is_held() {
            devices.push(Device::Microphone);
        }
        devices
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAMERA_ONLY: TabCapture = TabCapture {
        camera: DeviceState::Active,
        microphone: DeviceState::Idle,
    };
    const MICROPHONE_ONLY: TabCapture = TabCapture {
        camera: DeviceState::Idle,
        microphone: DeviceState::Active,
    };
    const BOTH: TabCapture = TabCapture {
        camera: DeviceState::Active,
        microphone: DeviceState::Active,
    };

    #[test]
    fn a_tab_shows_which_devices_its_page_holds() {
        assert_eq!(TabCapture::default().indicator(), CaptureIndicator::None);
        assert_eq!(CAMERA_ONLY.indicator(), CaptureIndicator::Camera);
        assert_eq!(MICROPHONE_ONLY.indicator(), CaptureIndicator::Microphone);
        assert_eq!(BOTH.indicator(), CaptureIndicator::CameraAndMicrophone);
        assert!(!TabCapture::default().is_capturing());
        for capture in [CAMERA_ONLY, MICROPHONE_ONLY, BOTH] {
            assert!(capture.is_capturing(), "{capture:?}");
        }
    }

    #[test]
    fn a_paused_capture_is_still_shown_and_still_counts() {
        let paused = TabCapture {
            camera: DeviceState::Muted,
            microphone: DeviceState::Idle,
        };
        assert!(paused.is_capturing());
        assert_eq!(paused.indicator(), CaptureIndicator::Camera);
        assert_eq!(paused.held_devices(), [Device::Camera]);
    }

    #[test]
    fn webkits_numbers_are_read_and_an_unknown_one_counts_as_capturing() {
        assert_eq!(TabCapture::from_webkit(0, 0), TabCapture::default());
        assert_eq!(TabCapture::from_webkit(1, 0), CAMERA_ONLY);
        assert_eq!(TabCapture::from_webkit(0, 1), MICROPHONE_ONLY);
        assert_eq!(
            TabCapture::from_webkit(2, 1),
            TabCapture {
                camera: DeviceState::Muted,
                microphone: DeviceState::Active
            }
        );
        assert_eq!(DeviceState::from_webkit(7), DeviceState::Active);
        assert_eq!(DeviceState::from_webkit(-1), DeviceState::Active);
    }

    #[test]
    fn the_menu_offers_to_stop_exactly_what_is_held() {
        assert!(TabCapture::default().held_devices().is_empty());
        assert_eq!(CAMERA_ONLY.held_devices(), [Device::Camera]);
        assert_eq!(MICROPHONE_ONLY.held_devices(), [Device::Microphone]);
        assert_eq!(BOTH.held_devices(), [Device::Camera, Device::Microphone]);
    }

    #[test]
    fn every_indicator_has_words_in_both_languages() {
        use crate::localization::{Language, text_in};
        assert_eq!(CaptureIndicator::None.description(), None);
        assert_eq!(CaptureIndicator::None.stop_title(), None);
        for indicator in [
            CaptureIndicator::Camera,
            CaptureIndicator::Microphone,
            CaptureIndicator::CameraAndMicrophone,
        ] {
            for language in Language::ALL {
                let description = indicator.description().expect("a description");
                let stop = indicator.stop_title().expect("a stop title");
                assert!(!text_in(language, description).is_empty());
                assert!(!text_in(language, stop).is_empty());
            }
        }
        assert_eq!(
            text_in(Language::English, Device::Camera.stop_title()),
            "Stop Camera"
        );
        assert_eq!(
            text_in(Language::Turkish, Device::Microphone.stop_title()),
            "Mikrofonu Durdur"
        );
    }
}
