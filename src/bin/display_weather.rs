#![no_std]
#![no_main]

use core::fmt::Write;

use bme280::i2c::AsyncBME280;
use defmt::export::display;
use defmt::*;
use embassy_executor::Spawner;
use embassy_stm32::exti::ExtiInput;
use embassy_stm32::gpio::Pull;
use embassy_stm32::{
    bind_interrupts,
    gpio::{Input, Output},
    i2c::{self, Config as I2cConfig, I2c, Master},
    mode::Async,
    peripherals,
    time::Hertz,
};
use embassy_sync::blocking_mutex::raw::RawMutex;
use embassy_time::Timer;
use embedded_graphics::image::{Image, ImageRaw};
use embedded_graphics::mono_font::ascii::FONT_6X10;
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::text::Text;
// use heapless::String;
use ssd1306::mode::BufferedGraphicsMode;
use ssd1306::prelude::*;
use ssd1306::{I2CDisplayInterface, Ssd1306};
use {defmt_rtt as _, panic_probe as _};

// Bind I2C1 interrupts to Embassy’s async driver
bind_interrupts!(struct Irqs {
    I2C1_EV => i2c::EventInterruptHandler<peripherals::I2C1>;
    I2C1_ER => i2c::ErrorInterruptHandler<peripherals::I2C1>;

    I2C2_EV => i2c::EventInterruptHandler<peripherals::I2C2>;
    I2C2_ER => i2c::ErrorInterruptHandler<peripherals::I2C2>;
});

enum State {
    Temp,
    Pressure,
    Image,
    Busting,
    Image2,
    Image3,
}

struct Screen<'a, DI, SIZE: DisplaySize> {
    state: State,
    display: Ssd1306<DI, SIZE, BufferedGraphicsMode<SIZE>>,
    sensor: AsyncBME280<I2c<'a, Async, Master>>,
    text_style: MonoTextStyle<'a, BinaryColor>,
    img: Image<'a, ImageRaw<'a, BinaryColor>>,
    img2: Image<'a, ImageRaw<'a, BinaryColor>>,
    img3: Image<'a, ImageRaw<'a, BinaryColor>>,
}

impl<'a, DI: WriteOnlyDataCommand, SIZE: ssd1306::prelude::DisplaySize> Screen<'a, DI, SIZE> {
    fn new(
        display: Ssd1306<DI, SIZE, BufferedGraphicsMode<SIZE>>,
        sensor: AsyncBME280<I2c<'a, Async, Master>>,
        img: Image<'a, ImageRaw<'a, BinaryColor>>,
        img2: Image<'a, ImageRaw<'a, BinaryColor>>,
        img3: Image<'a, ImageRaw<'a, BinaryColor>>,
    ) -> Self {
        let text_style = MonoTextStyle::new(&FONT_6X10, BinaryColor::On);

        Self {
            state: State::Temp,
            display,
            sensor,
            text_style,
            img,
            img2,
            img3,
        }
    }

    async fn init(&mut self) {
        let mut delay = embassy_time::Delay;
        self.sensor.init(&mut delay).await.unwrap();
        self.display.init().unwrap();
    }

    async fn cycle(&mut self) {
        let mut delay = embassy_time::Delay;
        
        match self.state {
            State::Temp => {
                self.display.init().unwrap();
                // 1. read from sensor
                let measurements = self.sensor.measure(&mut delay).await.unwrap();
                // 2. store sensor reading in string => heapless
                // let mut temp = String::from_utf8(measurements.temperature)?;
                let mut temp = heapless::String::<64>::new();
                core::write!(&mut temp, "Temperature is {} C", measurements.temperature as i32).unwrap();
                // 3. create text struct with temp reading (embedded_graphics)
                Text::new(&temp, Point::new(5, 30), self.text_style)
                    .draw(&mut self.display)
                    .unwrap();
                // 4. draw on screen flush
                self.display.flush().unwrap();
                self.state = State::Pressure;
            }
            State::Pressure => {
                self.display.init().unwrap();
                let measurements =  self.sensor.measure(&mut delay).await.unwrap();
                let mut pressure = heapless::String::<64>::new();
                core::write!(&mut pressure, "Pressure is {} Pa", measurements.pressure as i32).unwrap();
                Text::new(&pressure, Point::new(5, 32), self.text_style).draw(&mut self.display).unwrap();
                self.display.flush().unwrap();
                self.state = State::Image;
            }
            State::Image => {
                self.display.init().unwrap();
                self.img.draw(&mut self.display).unwrap();
                self.display.flush().unwrap();
                self.state = State::Busting;
            }
            State::Busting => {
                self.display.init().unwrap();
                Text::new("Busting it down", Point::new(20, 32), self.text_style).draw(&mut self.display).unwrap();
                Text::new("sexual style", Point::new(25, 48), self.text_style).draw(&mut self.display).unwrap();
                self.display.flush().unwrap();
                self.state = State::Image2;
            }
            State::Image2 => {
                self.display.init().unwrap();
                self.img2.draw(&mut self.display).unwrap();
                self.display.flush().unwrap();
                self.state = State::Image3;
            }
            State::Image3 => {
                self.display.init().unwrap();
                self.img3.draw(&mut self.display).unwrap();
                self.display.flush().unwrap();
                self.state = State::Temp;
            }
        }
    }
}

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let p = embassy_stm32::init(Default::default());

    let mut i2c_cfg = I2cConfig::default();
    i2c_cfg.frequency = Hertz(400_000);
    let i2c = I2c::new(
        p.I2C1,
        p.PB8, // SCL
        p.PB9, // SDA
        Irqs, p.DMA1_CH6, p.DMA1_CH0, i2c_cfg,
    );

    // let shared_bus = I2cDevice::new(&i2c);

    let interface = I2CDisplayInterface::new(i2c);
    let mut display =
        Ssd1306::new(interface, DisplaySize128x64, DisplayRotation::Rotate0).into_buffered_graphics_mode();

    let raw: ImageRaw<BinaryColor> = ImageRaw::new(include_bytes!("../../bad_apple.raw"), 128);
    let im = Image::new(&raw, Point::new(0, 0));
    
    let raw2: ImageRaw<BinaryColor> = ImageRaw::new(include_bytes!("../../arch.raw"), 64);
    let im2 = Image::new(&raw2, Point::new(32, 0));
    
    let raw3: ImageRaw<BinaryColor> = ImageRaw::new(include_bytes!("../../sans.raw"), 64);
    let im3 = Image::new(&raw3, Point::new(32, 0));
    
    let i2c = I2c::new(
        p.I2C2,
        p.PB10, // SCL
        p.PB11, // SDA
        Irqs,
        p.DMA1_CH7,
        p.DMA1_CH3,
        Default::default(),
    );

    //button
    let sensor = bme280::i2c::AsyncBME280::new(i2c, 0x76);
    let mut button = ExtiInput::new(p.PA6, p.EXTI6, Pull::Down);
    //init Screen
    let mut my_screen = Screen::new(display, sensor, im, im2, im3);

    my_screen.init().await;

    loop {
        button.wait_for_high().await;
        button.wait_for_low().await;
        info!("here");
        my_screen.cycle().await;
    }
}
