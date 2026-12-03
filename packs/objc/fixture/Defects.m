@interface ShopController : NSObject
@property (nonatomic, strong) id<ShopDelegate> delegate;
@property (nonatomic, weak) id<ShopDelegate> goodDelegate;
@end

@implementation ShopController
- (void)dispatch:(SEL)action {
    [self performSelector:action];
    [self performSelector:@selector(refresh)];
}
@end
