// Isolated text-only renderer. One backend, DPI and size per process.
#define NOMINMAX
#include <windows.h>
#include <psapi.h>
#include <dwrite.h>
#include <d2d1.h>
#include <wrl/client.h>
#include <algorithm>
#include <chrono>
#include <cstdio>
#include <vector>
#include <string>
using Microsoft::WRL::ComPtr;
using Clock = std::chrono::steady_clock;
void check(HRESULT hr) {
    if (FAILED(hr)) { fprintf(stderr,"HRESULT %08lx\n",hr); exit(2); }
}
size_t memory() {
    PROCESS_MEMORY_COUNTERS_EX p{};
    if(!GetProcessMemoryInfo(GetCurrentProcess(),(PROCESS_MEMORY_COUNTERS*)&p,sizeof p)) exit(3);
    return p.PrivateUsage;
}
int main(int argc,char** argv) {
    if(argc!=4) return 1;
    const bool dw = std::string(argv[1])!="gdi";
    const int scale=std::string(argv[1])=="dw2"?2:1;
    const int dpi=atoi(argv[2]), size=atoi(argv[3]);
    if(dpi<96 || dpi>192 || size<12 || size>18) return 1;
    const int w=300*dpi/96,h=208*dpi/96,em=size*dpi/96;
    const wchar_t *face=L"Microsoft YaHei UI";
    const std::wstring text=L"轻笺 · 每日手记  /  12.24\n阅读中文 Aa 123，保持清晰。\n窗外的斜线 / \\  7:30  记录细节。\n整理参考资料，核对图表和实验数据，明天继续检查自然换行与标点位置。";
    const size_t base=memory();
    HDC dc=CreateCompatibleDC(nullptr);
    struct { BITMAPINFOHEADER bi; DWORD colors[2]; } info{};
    info.bi.biSize=sizeof(BITMAPINFOHEADER);
    info.bi.biWidth=dw?w*scale:w*4; info.bi.biHeight=dw?-h*scale:-4*h;
    info.bi.biPlanes=1; info.bi.biBitCount=dw?32:1;
    info.colors[1]=0xffffff;
    void* bits=nullptr;
    auto bm=CreateDIBSection(dc,(BITMAPINFO*)&info,DIB_RGB_COLORS,&bits,nullptr,0);
    if(!dc || !bm || !bits) return 2;
    auto old=SelectObject(dc,bm);
    std::vector<unsigned> coverage(w*h);
    ComPtr<IDWriteFactory> factory;
    ComPtr<IDWriteTextFormat> format;
    ComPtr<ID2D1Factory> d2;
    ComPtr<ID2D1DCRenderTarget> target;
    ComPtr<ID2D1SolidColorBrush> white;
    ComPtr<IDWriteTextLayout> layout;
    HFONT font=nullptr;
    HGDIOBJ prev=nullptr;
    using Resolve=void (*)(void*,int,int,unsigned*);
    Resolve resolve=nullptr;
    RECT rect={0,0,w,h};
    if(dw) {
        check(DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED,__uuidof(IDWriteFactory),
              reinterpret_cast<IUnknown**>(factory.GetAddressOf())));
        check(factory->CreateTextFormat(face,nullptr,DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,DWRITE_FONT_STRETCH_NORMAL,(float)em,L"zh-CN",&format));
        check(D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED,d2.GetAddressOf()));
        auto props=D2D1::RenderTargetProperties(D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM,D2D1_ALPHA_MODE_IGNORE),96,96);
        check(d2->CreateDCRenderTarget(&props,&target));
        RECT high={0,0,scale*w,scale*h};
        check(target->BindDC(dc,&high));
        if(scale==2) target->SetTransform(D2D1::Matrix3x2F::Scale(2.f,2.f));
        target->SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        ComPtr<IDWriteRenderingParams> params;
        check(factory->CreateCustomRenderingParams(1.8f,0.0f,0.0f,DWRITE_PIXEL_GEOMETRY_FLAT,
            DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,&params));
        if(scale==2) target->SetTextRenderingParams(params.Get());
        check(target->CreateSolidColorBrush(D2D1::ColorF(1,1,1,1),&white));
    } else {
        resolve=(Resolve)GetProcAddress(LoadLibraryW(L"mask.dll"),"resolve");
        if(!resolve) return 4;
        SetMapMode(dc,MM_ANISOTROPIC);
        SetWindowExtEx(dc,1,1,nullptr); SetViewportExtEx(dc,4,4,nullptr);
        SetBkMode(dc,TRANSPARENT); SetTextColor(dc,0xffffff);
        font=CreateFontW(-em,0,0,0,400,0,0,0,1,0,0,4,0,face);
        prev=SelectObject(dc,font);
    }
    const int pitch=((4*w+31)/32)*4;
    std::vector<double> times;
    for(int i=0;i<110;i++){
        const auto start=Clock::now();
        if(dw){
            layout.Reset();
            check(factory->CreateTextLayout(text.data(),(UINT32)text.size(),format.Get(),
                (float)w,(float)h,&layout));
            target->BeginDraw();
            target->Clear(D2D1::ColorF(0,0,0,1));
            target->DrawTextLayout(D2D1::Point2F(),layout.Get(),white.Get());
            check(target->EndDraw()); GdiFlush();
            if(scale==1) {
                for(int j=0;j<w*h;j++) coverage[j]=((unsigned*)bits)[j]&255;
            } else for(int y=0;y<h;y++) {
                auto row=(unsigned*)bits+4*w*y;
                for(int x=0;x<w;x++,row+=2)
                    coverage[y*w+x]=((row[0]&255)+(row[1]&255)+(row[2*w]&255)+(row[2*w+1]&255)+2)/4;
            }
        } else {
            memset(bits,0,pitch*h*4);
            if(!DrawTextW(dc,text.data(),(int)text.size(),&rect,DT_WORDBREAK|DT_EDITCONTROL|DT_NOPREFIX)) return 5;
            GdiFlush();
            resolve(bits,w,h,coverage.data());
        }
        if(i>=10) times.push_back(std::chrono::duration<double,std::micro>(Clock::now()-start).count());
    }
    const auto used=memory();
    int hits=0,total=0;
    if(dw) {
        for(UINT32 i=0;i<text.size();i++){
            if(iswspace(text[i]))continue;
            float x,y; DWRITE_HIT_TEST_METRICS m{},q{};
            check(layout->HitTestTextPosition(i,FALSE,&x,&y,&m));
            BOOL trailing,inside;
            check(layout->HitTestPoint(x+m.width*.25f,y+m.height*.5f,&trailing,&inside,&q));
            total++; if(inside && q.textPosition==i && !trailing) hits++;
        }
    }
    std::sort(times.begin(),times.end());
    printf("%s,%d,%d,%d,%d,%.1f,%.1f,%lld,%zu,%d,%d\n",argv[1],dpi,size,w,h,
        (times[49]+times[50])/2,times[94],(long long)used-(long long)base,used,hits,total);
    std::string path=std::string(argv[1])+argv[2]+"-"+argv[3]+".mask";
    FILE* file=nullptr;
    if(fopen_s(&file,path.c_str(),"wb")) return 6;
    for(auto a:coverage) putc(a,file);
    if(fclose(file))return 7;
    if(font){SelectObject(dc,prev);DeleteObject(font);}
    target.Reset(); SelectObject(dc,old); DeleteObject(bm); DeleteDC(dc);
}
