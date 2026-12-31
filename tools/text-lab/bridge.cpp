// QA-only overlay for Markdown runs. The UI thread owns one reusable target.
#define NOMINMAX
#include <windows.h>
#include <dwrite.h>
#include <d2d1.h>
#include <wrl/client.h>
#include <algorithm>
#include <cstdlib>
using Microsoft::WRL::ComPtr;

namespace {
struct Frame {
    ComPtr<IDWriteFactory> dw;
    ComPtr<ID2D1Factory> d2;
    ComPtr<ID2D1DCRenderTarget> target;
    ComPtr<ID2D1SolidColorBrush> brush;
    HDC dc = nullptr;
    HBITMAP bitmap = nullptr;
    HGDIOBJ old = nullptr;
    unsigned* bits = nullptr;
    int width=0,height=0,scale=0;
    bool drawing=false;

    void reset(){
        brush.Reset(); target.Reset();
        if(dc){SelectObject(dc,old);DeleteDC(dc);}
        if(bitmap) DeleteObject(bitmap);
        dc=nullptr; bitmap=nullptr; bits=nullptr;
    }
    ~Frame(){reset();}
    void setup(int w,int h,int factor){
        if(target && w==width && h==height && factor==scale) return;
        reset();
        width=w; height=h; scale=factor;
        if(!dw) check(DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED,__uuidof(IDWriteFactory),
                    reinterpret_cast<IUnknown**>(dw.GetAddressOf())));
        if(!d2) check(D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED,d2.GetAddressOf()));
        BITMAPINFO info{};
        auto& b=info.bmiHeader;
        b.biSize=sizeof b; b.biWidth=w*scale; b.biHeight=-h*scale;
        b.biPlanes=1; b.biBitCount=32;
        dc=CreateCompatibleDC(nullptr);
        bitmap=CreateDIBSection(dc,&info,DIB_RGB_COLORS,reinterpret_cast<void**>(&bits),nullptr,0);
        if(!dc || !bitmap || !(old=SelectObject(dc,bitmap))) std::abort();
        auto props=D2D1::RenderTargetProperties(D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM,D2D1_ALPHA_MODE_IGNORE),96,96);
        check(d2->CreateDCRenderTarget(&props,&target));
        RECT rect{0,0,w*scale,h*scale};
        check(target->BindDC(dc,&rect));
        target->SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        if(scale==2){
            target->SetTransform(D2D1::Matrix3x2F::Scale(2.f,2.f));
            ComPtr<IDWriteRenderingParams> params;
            check(dw->CreateCustomRenderingParams(1.8f,0.f,0.f,DWRITE_PIXEL_GEOMETRY_FLAT,
                DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,&params));
            target->SetTextRenderingParams(params.Get());
        }
        check(target->CreateSolidColorBrush(D2D1::ColorF(1,1,1,1),&brush));
    }
    static void check(HRESULT hr){if(FAILED(hr)) std::abort();}
} frame;
}

extern "C" __declspec(dllexport) void draw_run(HDC dc,int x,int y,const wchar_t* text,int len,
                                                int w,int h,int scale) {
    auto& f=frame;
    if(!f.drawing){
        f.setup(w,h,scale);
        f.target->BeginDraw();
        f.target->Clear(D2D1::ColorF(0,0,0,1));
        f.drawing=true;
    }
    LOGFONTW font{};
    if(!GetObjectW(GetCurrentObject(dc,OBJ_FONT),sizeof font,&font))std::abort();
    ComPtr<IDWriteTextFormat> fmt;
    f.check(f.dw->CreateTextFormat(font.lfFaceName,nullptr,(DWRITE_FONT_WEIGHT)font.lfWeight,
        font.lfItalic?DWRITE_FONT_STYLE_ITALIC:DWRITE_FONT_STYLE_NORMAL,
        DWRITE_FONT_STRETCH_NORMAL,(float)abs(font.lfHeight),L"zh-CN",&fmt));
    f.check(fmt->SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP));
    ComPtr<IDWriteTextLayout> layout;
    f.check(f.dw->CreateTextLayout(text,len,fmt.Get(),(float)w,(float)h,&layout));
    if(font.lfStrikeOut) f.check(layout->SetStrikethrough(TRUE,{0,(UINT32)len}));
    RECT clip{};
    if(!GetClipBox(dc,&clip))std::abort();
    f.target->PushAxisAlignedClip(D2D1::RectF((float)clip.left,(float)clip.top,
        (float)clip.right,(float)clip.bottom),D2D1_ANTIALIAS_MODE_ALIASED);
    f.target->DrawTextLayout(D2D1::Point2F((float)x,(float)y),layout.Get(),f.brush.Get());
    f.target->PopAxisAlignedClip();
}

extern "C" __declspec(dllexport) void finish_runs(unsigned* pixels,int w,int h){
    auto& f=frame;
    if(!f.drawing)return;
    if(w!=f.width || h!=f.height)std::abort();
    f.drawing=false;
    f.check(f.target->EndDraw());
    GdiFlush();
    for(int y=0;y<h;++y){
        auto row=f.bits+y*w*f.scale*f.scale;
        for(int x=0;x<w;++x,row+=f.scale){
            unsigned a=row[0]&255;
            if(f.scale==2)a=(a+(row[1]&255)+(row[2*w]&255)+(row[2*w+1]&255)+2)/4;
            pixels[y*w+x]=std::max(pixels[y*w+x],a);
        }
    }
}
